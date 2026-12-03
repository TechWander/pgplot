//! 抗锯齿光栅化器：多边形填充、折线描边、虚线、图像贴图。
//!
//! 填充采用「面积采样」解析法：对每条边按像素行求
//! ∫ clamp(x(t)-c, 0, 1) dt 的精确覆盖面积，写入差分数组后前缀和得到
//! 每像素覆盖率，因此斜边与细线都能得到正确、平滑的抗锯齿结果，
//! 且无需倍采样（性能与 PGPLOT 的整数画点方案相当或更好）。
//!
//! 多个图形统一在一次覆盖率累加中处理，重叠区域不会二次加深。

use crate::color::{ColorMap, Rgb};
use crate::frame::Frame;
use crate::geom::{clamp, Path, Polyline, Pt};

/// 虚线图案（单位：像素），`pattern[0]` 为实线段长，其后交替。
#[derive(Clone, Debug, Default)]
pub struct Dash {
    pub pattern: Vec<f32>,
    pub offset: f32,
}

impl Dash {
    /// PGPLOT 线型 2（dashed）：0.01 亮 / 0.006 暗，DC 单位。
    pub fn dashed(page_px: f32) -> Dash {
        Dash {
            pattern: vec![0.01 * page_px, 0.006 * page_px],
            offset: 0.0,
        }
    }
    /// PGPLOT 线型 3（dotted）：0.001 亮 / 0.003 暗，DC 单位。
    pub fn dotted(page_px: f32) -> Dash {
        Dash {
            pattern: vec![0.001 * page_px, 0.003 * page_px],
            offset: 0.0,
        }
    }
}

// 差分累加缓冲：按线程复用，避免每次填充都分配 O(w) 内存
thread_local! {
    static TAKE_BUF: std::cell::RefCell<Vec<f32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// 半边宽度大于该值时使用轮廓+圆角，否则走 Wu 快速路径。
const HAIRLINE: f32 = 1.2;

#[derive(Clone, Copy)]
struct Edge {
    /// 顶端 y
    ytop: f32,
    /// 底端 y
    ybot: f32,
    /// y = ytop 处的 x
    xtop: f32,
    /// dx/dy
    dxdy: f32,
    /// 方向（+1 / -1）
    dir: f32,
}

fn make_edges(pts: &[Pt], closed: bool, out: &mut Vec<Edge>) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let last = if closed { n } else { n - 1 };
    for i in 0..last {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        if a.y == b.y {
            continue; // 水平边不产生覆盖
        }
        let (mut x0, mut y0, mut x1, mut y1, mut dir) = (a.x, a.y, b.x, b.y, 1.0f32);
        if y0 > y1 {
            std::mem::swap(&mut x0, &mut x1);
            std::mem::swap(&mut y0, &mut y1);
            dir = -1.0;
        }
        out.push(Edge {
            ytop: y0,
            ybot: y1,
            xtop: x0,
            dxdy: if y1 > y0 { (x1 - x0) / (y1 - y0) } else { 0.0 },
            dir,
        });
    }
}

/// ∫_{t0}^{t1} clamp(a + d·t, 0, 1) dt —— 线性函数裁剪后的精确面积。
fn clamped_area(a: f32, d: f32, t0: f32, t1: f32) -> f32 {
    if t1 <= t0 {
        return 0.0;
    }
    if d.abs() < 1e-9 {
        return (t1 - t0) * clamp(a, 0.0, 1.0);
    }
    // 分段点：f=0 与 f=1
    let r0 = -a / d;
    let r1 = (1.0 - a) / d;
    let mut cuts = [t0, t1, r0, r1];
    cuts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let mut acc = 0.0f32;
    for w in cuts.windows(2) {
        let u = w[0].max(t0);
        let v = w[1].min(t1);
        if v <= u {
            continue;
        }
        let mid = a + d * (u + v) * 0.5;
        if mid <= 0.0 {
            continue;
        }
        if mid >= 1.0 {
            acc += v - u;
            continue;
        }
        // 线性段：∫ (a + d t) dt
        acc += a * (v - u) + d * (v * v - u * u) * 0.5;
    }
    acc.max(0.0)
}

/// 用非零环绕规则填充一组闭合轮廓（重叠部分只计一次）。
///
/// `shapes` 中每个多边形视为独立闭合轮廓，少于 3 点的被忽略。
pub fn fill_shapes(fr: &mut Frame, shapes: &[Polyline], color: Rgb) {
    let mut edges: Vec<Edge> = Vec::new();
    let mut min_y = f32::MAX;
    let mut max_y = f32::MIN;
    for s in shapes {
        if s.len() < 3 {
            continue;
        }
        make_edges(s, true, &mut edges);
        for p in s {
            if p.y < min_y {
                min_y = p.y;
            }
            if p.y > max_y {
                max_y = p.y;
            }
        }
    }
    if edges.is_empty() {
        return;
    }
    let clip = fr
        .clip()
        .unwrap_or((0, 0, fr.width as i32, fr.height as i32));
    let y_start = (min_y.floor() as i32).max(clip.1).max(0);
    let y_end = (max_y.ceil() as i32).min(clip.3).min(fr.height as i32);
    if y_end <= y_start {
        return;
    }
    rasterize_rows(fr, edges, color, y_start, y_end);
}

/// 逐行扫描：活动边表 → 每列精确覆盖 → 差分累加 → 前缀和 → 混合。
///
/// 对单边 `e`、某列 `c`，该行带内的精确覆盖贡献为
///
/// \[ F_e(c) = \int_{t_0}^{t_1} \operatorname{clamp}(x_e(t) - c,\,0,\,1)\,dt \]
///
/// 其中 `x_e(t) = x_r + dxdy·t`，`t = y - row`。`F_e(c)` 关于 `c` 单调
/// （左侧恒为 `h`、右侧恒为 0），因此只需在跃变窗口内写入差分数组，
/// 再从 `Σ dir_e·F_e(0)` 起前缀和即可还原每列的环绕覆盖。
fn rasterize_rows(fr: &mut Frame, mut edges: Vec<Edge>, color: Rgb, y_start: i32, y_end: i32) {
    edges.sort_by(|a, b| {
        a.ytop
            .partial_cmp(&b.ytop)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let w = fr.width as usize;
    let wc = w as i32;
    // 复用差分数组：从线程局部存储中取出，函数结束时放回
    let mut cover = TAKE_BUF.with(|b| {
        let mut slot = b.borrow_mut();
        let mut buf = std::mem::take(&mut *slot);
        buf.clear();
        buf.resize(w.max(1), 0.0);
        buf
    });
    let mut active: Vec<Edge> = Vec::new();
    let mut rowseg: Vec<RowEdge> = Vec::new();
    let mut ei = 0usize;
    for row in y_start..y_end {
        let ry = row as f32;
        while ei < edges.len() && edges[ei].ytop < ry + 1.0 {
            active.push(edges[ei]);
            ei += 1;
        }
        active.retain(|e| e.ybot > ry);
        if active.is_empty() {
            continue;
        }
        rowseg.clear();
        let mut col_lo = wc; // 可能有覆盖的最左列
        let mut col_hi = -1i32; // 需要前缀求和的最右列
        for e in active.iter() {
            let ya = e.ytop.max(ry);
            let yb = e.ybot.min(ry + 1.0);
            if yb <= ya {
                continue;
            }
            let (t0, t1, h) = (ya - ry, yb - ry, yb - ya);
            // x(t) = xr + dxdy·t，t 以行为原点
            let xr = e.xtop + e.dxdy * (ry - e.ytop);
            let xa = xr + e.dxdy * t0;
            let xb = xr + e.dxdy * t1;
            let (cmin, cmax) = if xa <= xb { (xa, xb) } else { (xb, xa) };
            // F(c)=h 对所有 c < c_first；F(c)=0 对所有 c > c_last
            let c_first = (cmin - 1.0).floor() as i32 + 1;
            let c_last = cmax.ceil() as i32 - 1;
            if c_first < col_lo {
                col_lo = c_first;
            }
            if c_last + 1 > col_hi {
                col_hi = c_last + 1;
            }
            rowseg.push(RowEdge {
                dir: e.dir,
                xr,
                dxdy: e.dxdy,
                t0,
                t1,
                h,
                c_first,
                c_last,
            });
        }
        if rowseg.is_empty() {
            continue;
        }
        let k0 = col_lo.max(0);
        let k1 = col_hi.min(wc - 1);
        if k1 < k0 {
            // 本行的边全在画布右侧之外（其它行可能仍可见）
            continue;
        }
        for c in cover.iter_mut().take((k1 + 1) as usize).skip(k0 as usize) {
            *c = 0.0;
        }
        // 写入差分；起点值为 k0 处的真实累加量
        let mut acc0 = 0.0f32;
        for s in rowseg.iter() {
            acc0 += s.dir * s.f_at(k0);
            let a = s.c_first.max(k0);
            let b = (s.c_last + 1).min(k1);
            for k in a..=b {
                cover[k as usize] += s.dir * (s.f_at(k) - s.f_at(k - 1));
            }
        }
        // 前缀和 → 覆盖率 → 混合
        let mut acc = acc0;
        for c in k0..=k1 {
            if c > k0 {
                acc += cover[c as usize];
            }
            let cov = acc.abs();
            if cov <= 0.002 {
                continue;
            }
            fr.put(c, row, color, cov.min(1.0));
        }
    }
    TAKE_BUF.with(|b| *b.borrow_mut() = cover);
}

/// 单边在单一行带内的预计算量（避免逐列重复求交点）。
#[derive(Clone, Copy)]
struct RowEdge {
    dir: f32,
    xr: f32,
    dxdy: f32,
    t0: f32,
    t1: f32,
    h: f32,
    c_first: i32,
    c_last: i32,
}

impl RowEdge {
    /// F(c) = ∫ clamp(x(t)-c, 0, 1) dt（含跃变窗口外的常量延拓）。
    #[inline]
    fn f_at(&self, c: i32) -> f32 {
        if c < self.c_first {
            self.h
        } else if c > self.c_last {
            0.0
        } else {
            clamped_area(self.xr - c as f32, self.dxdy, self.t0, self.t1)
        }
    }
}

/// 填充单个多边形。
pub fn fill_polygon(fr: &mut Frame, pts: &[Pt], color: Rgb) {
    if pts.len() < 3 {
        return;
    }
    fill_shapes(fr, std::slice::from_ref(&pts.to_vec()), color);
}
/// 填充矩形（像素坐标，y 向下）。
pub fn fill_rect(fr: &mut Frame, x: f32, y: f32, w: f32, h: f32, color: Rgb) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let pts = vec![
        Pt::new(x, y),
        Pt::new(x + w, y),
        Pt::new(x + w, y + h),
        Pt::new(x, y + h),
    ];
    fill_shapes(fr, &[pts], color);
}

/// Xiaolin Wu 抗锯齿直线（细线快速路径）。
fn line_wu(fr: &mut Frame, p0: Pt, p1: Pt, color: Rgb, intensity: f32) {
    let steep = (p1.y - p0.y).abs() > (p1.x - p0.x).abs();
    let (mut x0, mut y0, mut x1, mut y1) = (p0.x, p0.y, p1.x, p1.y);
    if steep {
        std::mem::swap(&mut x0, &mut y0);
        std::mem::swap(&mut x1, &mut y1);
    }
    if x0 > x1 {
        std::mem::swap(&mut x0, &mut x1);
        std::mem::swap(&mut y0, &mut y1);
    }
    let dx = x1 - x0;
    let dy = y1 - y0;
    let gradient = if dx.abs() < 1e-9 { 1.0 } else { dy / dx };
    let ip = |v: f32| v - v.floor();
    let fe = |v: f32| v.floor() as i32;
    // 第一段
    let mut xend = x0.round();
    let mut yend = y0 + gradient * (xend - x0);
    let xgap = 1.0 - ip(x0 + 0.5);
    let xpxl1 = xend as i32;
    let ypxl1 = fe(yend);
    if steep {
        fr.put(ypxl1, xpxl1, color, (1.0 - ip(yend)) * xgap * intensity);
        fr.put(ypxl1 + 1, xpxl1, color, ip(yend) * xgap * intensity);
    } else {
        fr.put(xpxl1, ypxl1, color, (1.0 - ip(yend)) * xgap * intensity);
        fr.put(xpxl1, ypxl1 + 1, color, ip(yend) * xgap * intensity);
    }
    let mut intery = yend + gradient;
    // 第二段
    xend = x1.round();
    yend = y1 + gradient * (xend - x1);
    let xgap2 = ip(x0 + 0.5);
    let xpxl2 = xend as i32;
    let ypxl2 = fe(yend);
    if steep {
        fr.put(ypxl2, xpxl2, color, (1.0 - ip(yend)) * xgap2 * intensity);
        fr.put(ypxl2 + 1, xpxl2, color, ip(yend) * xgap2 * intensity);
    } else {
        fr.put(xpxl2, ypxl2, color, (1.0 - ip(yend)) * xgap2 * intensity);
        fr.put(xpxl2, ypxl2 + 1, color, ip(yend) * xgap2 * intensity);
    }
    // 中间
    if steep {
        for x in (xpxl1 + 1)..xpxl2 {
            let y = intery.floor() as i32;
            fr.put(y, x, color, (1.0 - ip(intery)) * intensity);
            fr.put(y + 1, x, color, ip(intery) * intensity);
            intery += gradient;
        }
    } else {
        for x in (xpxl1 + 1)..xpxl2 {
            let y = intery.floor() as i32;
            fr.put(x, y, color, (1.0 - ip(intery)) * intensity);
            fr.put(x, y + 1, color, ip(intery) * intensity);
            intery += gradient;
        }
    }
}

/// 描边一条折线。`width` 为像素宽度。
pub fn stroke(fr: &mut Frame, pts: &[Pt], width: f32, color: Rgb, dash: Option<&Dash>) {
    if pts.is_empty() || width <= 0.0 {
        return;
    }
    if pts.len() == 1 {
        // 单点：画一个方形点
        let p = pts[0];
        fill_rect(
            fr,
            p.x - width * 0.5,
            p.y - width * 0.5,
            width,
            width,
            color,
        );
        return;
    }
    let segments: Vec<Polyline> = if let Some(d) = dash {
        if d.pattern.is_empty() {
            vec![pts.to_vec()]
        } else {
            dash_polyline(pts, &d.pattern, d.offset)
        }
    } else {
        vec![pts.to_vec()]
    };
    let hw = width * 0.5;
    if width <= HAIRLINE {
        let inten = clamp(width / HAIRLINE, 0.25, 1.0);
        for seg in &segments {
            for w in seg.windows(2) {
                line_wu(fr, w[0], w[1], color, inten);
            }
        }
        return;
    }
    let mut shapes: Vec<Polyline> = Vec::new();
    for seg in &segments {
        if seg.len() < 2 {
            continue;
        }
        // 每段一个四边形 + 端点/拐角圆帽
        for w in seg.windows(2) {
            let (a, b) = (w[0], w[1]);
            let d = b - a;
            let l = d.len();
            if l < 1e-6 {
                continue;
            }
            let n = Pt::new(-d.y / l * hw, d.x / l * hw);
            shapes.push(vec![a + n, b + n, b - n, a - n]);
        }
        // 圆帽/圆角：在每段端点补一个圆盘，保证连续折线视觉平滑
        let disc_needed = width > 2.0;
        if disc_needed {
            for (i, p) in seg.iter().enumerate() {
                let is_end = i == 0 || i == seg.len() - 1;
                if !is_end {
                    // 内部点：只有拐角较大时才需要圆盘
                    let d1 = *p - seg[i - 1];
                    let d2 = seg[i + 1] - *p;
                    let l1 = d1.len().max(1e-6);
                    let l2 = d2.len().max(1e-6);
                    let cos = clamp(d1.dot(d2) / (l1 * l2), -1.0, 1.0);
                    if cos > 0.9 {
                        continue;
                    }
                }
                shapes.push(disc(*p, hw, 12));
            }
        }
    }
    if !shapes.is_empty() {
        fill_shapes(fr, &shapes, color);
    }
}

/// 描边一组路径（例如文本笔画）。
pub fn stroke_path(fr: &mut Frame, path: &Path, width: f32, color: Rgb, dash: Option<&Dash>) {
    for p in path {
        stroke(fr, p, width, color, dash);
    }
}

/// 生成近似圆盘（正多边形）。
pub fn disc(c: Pt, r: f32, n: usize) -> Polyline {
    let n = n.max(6);
    (0..n)
        .map(|i| {
            let a = std::f32::consts::PI * 2.0 * i as f32 / n as f32;
            Pt::new(c.x + a.cos() * r, c.y + a.sin() * r)
        })
        .collect()
}

/// 按虚线图案把折线拆分为若干子折线。
pub fn dash_polyline(pts: &[Pt], pattern: &[f32], offset: f32) -> Vec<Polyline> {
    let mut out: Vec<Polyline> = Vec::new();
    if pts.len() < 2 || pattern.is_empty() {
        out.push(pts.to_vec());
        return out;
    }
    let total: f32 = pattern.iter().sum::<f32>().max(1e-6);
    let mut cur = Vec::new();
    let mut pi = 0usize; // 当前图案索引（偶数=画）
    let mut remain = pattern[0];
    // 处理起始偏移
    let mut skip = offset % total;
    while skip > 0.0 {
        if skip >= remain {
            skip -= remain;
            pi = (pi + 1) % pattern.len();
            remain = pattern[pi];
        } else {
            remain -= skip;
            skip = 0.0;
        }
    }
    let mut drawing = pi.is_multiple_of(2);
    if drawing && !remain.is_finite() {
        remain = 0.0;
    }
    for w in pts.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let seg = b - a;
        let mut left = seg.len();
        if left <= 0.0 {
            continue;
        }
        let dirv = seg * (1.0 / left);
        loop {
            if remain <= left {
                // 走完 remain 长度，到达图案切换点
                let p = a + dirv * remain;
                if drawing {
                    if cur.is_empty() {
                        cur.push(a);
                    }
                    cur.push(p);
                    out.push(std::mem::take(&mut cur));
                }
                left -= remain;
                a = p;
                pi = (pi + 1) % pattern.len();
                remain = pattern[pi];
                drawing = pi.is_multiple_of(2);
                if drawing {
                    cur = vec![a];
                }
                if left <= 1e-6 {
                    break;
                }
            } else {
                // 本段内不切换
                if drawing {
                    if cur.is_empty() {
                        cur.push(a);
                    }
                    cur.push(b);
                }
                remain -= left;
                break;
            }
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    // 过滤退化段
    out.retain(|p| p.len() >= 2);
    if out.is_empty() {
        // 全空的图案（例如点长为 0）→ 退化为实线，避免图形消失
        out.push(pts.to_vec());
    }
    out
}

/// 索引图像贴图（PGIMAG / PGGRAY / PGPIXL 使用）。
///
/// * `dst` —— 目标矩形（像素坐标，y 向下）
/// * `img` —— 索引数据，`palette` 给出索引 → 颜色
/// * `smooth` —— true 时在 RGB 空间双线性插值
pub fn draw_indexed(
    fr: &mut Frame,
    dst: (f32, f32, f32, f32),
    img: &crate::image::Image,
    map: &ColorMap,
    smooth: bool,
) {
    let (x0, y0, x1, y1) = dst;
    let w = (x1 - x0).round() as i32;
    let h = (y1 - y0).round() as i32;
    if w <= 0 || h <= 0 || img.w == 0 || img.h == 0 {
        return;
    }
    let sx = img.w as f32 / w as f32;
    let sy = img.h as f32 / h as f32;
    for j in 0..h {
        let fy = (j as f32 + 0.5) * sy - 0.5;
        for i in 0..w {
            let fx = (i as f32 + 0.5) * sx - 0.5;
            let c = if smooth {
                img.sample_bilinear(fx, fy, map)
            } else {
                img.sample_nearest(fx, fy, map)
            };
            fr.put(x0 as i32 + i, y0 as i32 + j, c, 1.0);
        }
    }
}

/// 直接以 RGBA 像素贴图（远程光栅模式使用）。
pub fn blit_rgba(fr: &mut Frame, x: i32, y: i32, src: &[u8], w: u32, h: u32) {
    for j in 0..h as i32 {
        for i in 0..w as i32 {
            let k = ((j * w as i32 + i) as usize) * 4;
            if k + 3 >= src.len() {
                continue;
            }
            fr.put(x + i, y + j, Rgb::new(src[k], src[k + 1], src[k + 2]), 1.0);
        }
    }
}

/// 以 DC 坐标画一条线（供驱动直接调用；内部转像素）。
pub fn line_d(
    fr: &mut Frame,
    p0: (f32, f32),
    p1: (f32, f32),
    width: f32,
    color: Rgb,
    dash: Option<&Dash>,
) {
    stroke(
        fr,
        &[Pt::new(p0.0, p0.1), Pt::new(p1.0, p1.1)],
        width,
        color,
        dash,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgb;

    #[test]
    fn clamped_area_cases() {
        // 常函数 f(t)=0.5, t∈[0,1] → 0.5
        assert!((clamped_area(0.5, 0.0, 0.0, 1.0) - 0.5).abs() < 1e-6);
        // 从 0 线性增到 1 → 面积 0.5
        assert!((clamped_area(0.0, 1.0, 0.0, 1.0) - 0.5).abs() < 1e-6);
        // 完全在右侧（<=0）→ 0
        assert!(clamped_area(-3.0, 1.0, 0.0, 0.5).abs() < 1e-6);
        // 完全覆盖 → 长度
        assert!((clamped_area(2.0, 1.0, 0.0, 1.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn axis_aligned_rect_area() {
        let mut fr = Frame::new(40, 40);
        fr.clear(Rgb::new(0, 0, 0));
        fill_rect(&mut fr, 10.0, 10.0, 10.0, 10.0, Rgb::new(255, 255, 255));
        // 10x10 应精确覆盖 100 个像素（可能因角点采样有 ±2 抖动）
        let n = fr.count_non_background(Rgb::new(0, 0, 0));
        assert!((98..=104).contains(&n), "覆盖像素数 {}", n);
        assert_eq!(fr.get(15, 15), Rgb::new(255, 255, 255));
        assert_eq!(fr.get(5, 5), Rgb::new(0, 0, 0));
    }

    #[test]
    fn diagonal_line_is_antialiased() {
        let mut fr = Frame::new(64, 64);
        fr.clear(Rgb::new(0, 0, 0));
        stroke(
            &mut fr,
            &[Pt::new(2.0, 2.0), Pt::new(60.0, 40.0)],
            1.0,
            Rgb::new(255, 255, 255),
            None,
        );
        let n = fr.count_non_background(Rgb::new(0, 0, 0));
        // 应有大量半透明像素（介于 0 与 255 之间）
        let partial = fr
            .iter_pixels()
            .filter(|(_, _, c)| c.r > 0 && c.r < 255)
            .count();
        assert!(n > 50, "像素数 {}", n);
        assert!(partial > 20, "半透明像素数 {}", partial);
    }

    #[test]
    fn thick_line_and_thin_line_area() {
        let mk = |w: f32| {
            let mut fr = Frame::new(64, 64);
            fr.clear(Rgb::new(0, 0, 0));
            stroke(
                &mut fr,
                &[Pt::new(4.0, 32.0), Pt::new(60.0, 32.0)],
                w,
                Rgb::new(255, 255, 255),
                None,
            );
            fr.iter_pixels().filter(|(_, _, c)| c.r > 128).count()
        };
        let a1 = mk(1.0);
        let a3 = mk(3.0);
        assert!(a3 > a1 * 2, "3px 应明显比 1px 粗: {} vs {}", a3, a1);
    }

    #[test]
    fn dash_splits_segments() {
        let pts = vec![Pt::new(0.0, 0.0), Pt::new(100.0, 0.0)];
        let segs = dash_polyline(&pts, &[10.0, 10.0], 0.0);
        assert!(segs.len() >= 4, "段数 {}", segs.len());
        for s in &segs {
            let d = s[s.len() - 1].x - s[0].x;
            assert!(d <= 10.5 && d > 5.0, "子段长度 {}", d);
        }
    }

    #[test]
    fn clip_respected_in_fill() {
        let mut fr = Frame::new(50, 50);
        fr.clear(Rgb::new(0, 0, 0));
        fr.set_clip(Some((0, 0, 25, 50)));
        fill_rect(&mut fr, 0.0, 0.0, 50.0, 50.0, Rgb::new(255, 255, 255));
        assert_eq!(fr.get(24, 25), Rgb::new(255, 255, 255));
        assert_eq!(fr.get(30, 25), Rgb::new(0, 0, 0));
    }

    #[test]
    fn overlapping_shapes_not_double_dark() {
        let mut fr = Frame::new(64, 64);
        fr.clear(Rgb::new(0, 0, 0));
        let a = vec![
            Pt::new(10.0, 10.0),
            Pt::new(40.0, 10.0),
            Pt::new(40.0, 40.0),
            Pt::new(10.0, 40.0),
        ];
        let b = vec![
            Pt::new(20.0, 20.0),
            Pt::new(50.0, 20.0),
            Pt::new(50.0, 50.0),
            Pt::new(20.0, 50.0),
        ];
        fill_shapes(&mut fr, &[a, b], Rgb::new(128, 128, 128));
        // 重叠区仍应是 128 而不是更亮
        assert_eq!(fr.get(30, 30), Rgb::new(128, 128, 128));
        assert_eq!(fr.get(15, 15), Rgb::new(128, 128, 128));
    }
}
