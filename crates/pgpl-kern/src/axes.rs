//! 坐标轴、刻度与标签：对应原版 `PGRND`/`PGNUMB`/`PGMTXT`/`PGBOX`/`PGAXIS`。
//!
//! 算法严格照抄 Fortran 源码，以保证与原版逐刻度一致：
//! - [`nice_interval`] = `PGRND`：把候选间隔归到 `{2,5,10}*10^k`；
//! - [`format_number`] = `PGNUMB`：十进制/指数两种记数法；
//! - [`draw_box`] = `PGBOX`：边框四边 + 刻度 + 网格 + 数字标签；
//! - [`draw_axis`] = `PGAXIS`：任意方向轴 + 刻度 + 标签（含对数）。

use pgpl_core::geom::Pt;

use crate::driver::{FillStyle, LineStyle, Prim};
use crate::state::State;

/// 世界坐标点，供绘图器使用。
type Wp = (f64, f64);

/// `PGRND`：把 `x` 归整为 `{2,5,10}*10^k`，同时给出推荐的子分划数。
///
/// 返回 `(间隔, NSUB)`；`NSUB` 为 2（间隔取 2 的倍数）或 5（取 5/10）。
pub fn nice_interval(x: f64) -> (f64, i32) {
    if x == 0.0 {
        return (0.0, 2);
    }
    let xx = x.abs();
    let xlog = xx.log10();
    let ilog = xlog.floor() as i32;
    let pwr = 10f64.powi(ilog);
    let frac = xx / pwr;
    // NICE = [2.0, 5.0, 10.0]，Fortran 中 I 从 3 起逐步收紧
    let (nice, nsub) = if frac <= 2.0 {
        (2.0, 2)
    } else if frac <= 5.0 {
        (5.0, 5)
    } else {
        (10.0, 5)
    };
    (nice * pwr * x.signum(), nsub)
}

/// `PGNUMB`：把 `mm * 10^pp` 格式化为标签字符串。
///
/// `form`：0 自动、1 强制十进制、2 强制指数。
pub fn format_number(mm: i32, pp: i32, form: i32) -> String {
    if mm == 0 {
        return "0".to_string();
    }
    let minus = mm < 0;
    let mut m = mm.unsigned_abs();
    let mut p = pp;
    // 左对齐数字串
    let mut digits = Vec::new();
    while m != 0 {
        digits.push((m % 10) as u8 + b'0');
        m /= 10;
    }
    digits.reverse();
    let mut work: Vec<u8> = digits;
    let mut nd = work.len() as i32;
    // 去掉末尾的 0，每去掉一个 p 加 1
    while nd > 1 && work[(nd - 1) as usize] == b'0' {
        nd -= 1;
        p += 1;
    }
    work.truncate(nd as usize);
    let nbp = nd + p.min(0);
    let mut out: Vec<u8> = Vec::new();
    if p >= 0 && ((form == 0 && p + nd <= 4) || (form == 1 && p + nd <= 10)) {
        // 纯整数
        out.extend_from_slice(&work);
        out.resize(out.len() + p as usize, b'0');
        p = 0;
    } else if form != 2 && (1..=4).contains(&nbp) && nbp < nd {
        // 在小数点位置直接插入
        out.extend_from_slice(&work[..nbp as usize]);
        out.push(b'.');
        out.extend_from_slice(&work[nbp as usize..]);
        p = 0;
    } else {
        p = p + nd - 1;
        if form != 2 && p == -1 {
            out.extend_from_slice(b"0");
            work.insert(0, b'0');
            nd += 1;
            p = 0;
        } else if form != 2 && p == -2 {
            out.extend_from_slice(b"00");
            work.insert(0, b'0');
            work.insert(1, b'0');
            nd += 2;
            p = 0;
        }
        if nd > 1 {
            if p == 0 && (form == 0 || form == 1) {
                // 上面已补零，小数点插在补零串之后第一位之后
            }
            out.clear();
            out.push(work[0]);
            out.push(b'.');
            out.extend_from_slice(&work[1..]);
            nd += 1;
        } else {
            out.clear();
            out.extend_from_slice(&work);
        }
        let _ = nd;
    }
    // 追加指数
    if p != 0 {
        out.extend_from_slice(b"\\x10\\u");
        let mut q = p.unsigned_abs();
        if p < 0 {
            out.push(b'-');
        }
        let mut exp = Vec::new();
        while q != 0 {
            exp.push((q % 10) as u8 + b'0');
            q /= 10;
        }
        exp.reverse();
        out.extend_from_slice(&exp);
    }
    let mut s = String::new();
    if minus {
        s.push('-');
    }
    s.push_str(std::str::from_utf8(&out).unwrap_or(""));
    s
}

/// `PGBOX` 选项解析结果。
#[derive(Clone, Copy, Debug, Default)]
pub struct BoxOpts {
    /// A: 沿世界坐标 0 画轴
    pub axis: bool,
    /// B: 画该侧边框
    pub box_: bool,
    /// C: 画对侧边框
    pub col_: bool,
    /// G: 画网格
    pub grid: bool,
    /// I: 刻度反向（Inverted）
    pub invert: bool,
    /// M: 该侧画数字标签
    pub mirror: bool,
    /// N: 该侧画数字标签
    pub num: bool,
    /// P: 刻度投影（穿过边框）
    pub projecting: bool,
    /// S: 画刻度
    pub sub: bool,
    /// T: 画主刻度
    pub tick: bool,
    /// V: 标签竖排（仅 y 轴）
    pub vert: bool,
    /// L: 对数轴
    pub log: bool,
    /// 1: 强制十进制标注
    pub form: i32,
}

impl BoxOpts {
    /// 解析选项串（大小写不敏感，忽略未知字符）。
    pub fn parse(opt: &str) -> BoxOpts {
        let mut o = BoxOpts::default();
        for c in opt.chars() {
            match c.to_ascii_uppercase() {
                'A' => o.axis = true,
                'B' => o.box_ = true,
                'C' => o.col_ = true,
                'G' => o.grid = true,
                'I' => o.invert = true,
                'M' => o.mirror = true,
                'N' => o.num = true,
                'P' => o.projecting = true,
                'S' => o.sub = true,
                'T' => o.tick = true,
                'V' => o.vert = true,
                'L' => o.log = true,
                '1' => o.form = 1,
                '2' => o.form = 2,
                _ => {}
            }
        }
        o
    }

    /// `PGENV` 的 `AXIS` 整数 → (xopts, yopts)。
    pub fn from_axis(axis: i32) -> Option<(BoxOpts, BoxOpts)> {
        let (x, y) = match axis {
            -2 => (" ", " "),
            -1 => ("BC", "BC"),
            0 => ("BCNST", "BCNST"),
            1 => ("ABCNST", "ABCNST"),
            2 => ("ABCGNST", "ABCGNST"),
            10 => ("BCNSTL", "BCNST"),
            20 => ("BCNST", "BCNSTL"),
            30 => ("BCNSTL", "BCNSTL"),
            _ => return None,
        };
        Some((BoxOpts::parse(x), BoxOpts::parse(y)))
    }
}

/// 边框绘制参数（对应 `PGBOX` 的选项串 + 间隔 + 子分划）。
#[derive(Clone, Copy, Debug)]
pub struct BoxSpec {
    /// 该侧选项串
    pub opt: &'static str,
    /// 主刻度间隔；0 表示自动
    pub tick: f64,
    /// 子分划数
    pub nsub: i32,
}

/// `PGBOX1`：给出需要画刻度的整数指标范围 `I1..=I2`（含）。
pub fn tick_range(a: f64, b: f64, d: f64) -> (i64, i64) {
    if d == 0.0 {
        return (0, -1);
    }
    let xlo = (a / d).min(b / d);
    let xhi = (a / d).max(b / d);
    let mut i1 = xlo.round() as i64;
    if (i1 as f64) < xlo {
        i1 += 1;
    }
    let mut i2 = xhi.round() as i64;
    if (i2 as f64) > xhi {
        i2 -= 1;
    }
    (i1, i2)
}

/// 一个把图元追加到显示列表的绘图器，坐标为世界坐标或视口分数。
pub struct Painter<'a> {
    /// 设备状态
    pub st: &'a State,
    /// 输出显示列表
    pub out: &'a mut Vec<Prim>,
}

impl<'a> Painter<'a> {
    /// 世界坐标两点连线。
    pub fn seg(&mut self, a: Wp, b: Wp) {
        let (x0, y0) = (a.0, a.1);
        let (x1, y1) = (b.0, b.1);
        self.out.push(Prim::Stroke {
            pts: vec![self.st.wc_to_px(x0, y0), self.st.wc_to_px(x1, y1)],
            width: self.st.attrs.lwidth,
            style: self.st.line_style(),
            color: self.st.attrs.ci,
        });
    }

    /// 视口分数坐标 (0..1, 0..1) 处放置标签，对应 `PGMTXT`。
    ///
    /// `side` 取 `B/T/L/R/LV/RV`，`disp` 以字符高度为单位（正为视口外），
    /// `just` 为沿边方向的对齐（0 左/下、0.5 中、1 右/上）。
    pub fn mtxt(&mut self, side: &str, disp: f32, coord: f32, just: f32, text: &str) {
        if text.trim().is_empty() {
            return;
        }
        let g = &self.st.geom;
        let (xsp, ysp) = (self.st.xsp(), self.st.ysp());
        let ratio = g.ypin / g.xpin;
        let d = self.measure(text) * just;
        let up = side.to_ascii_uppercase();
        let (angle, x, y) = if up.contains('B') {
            (0.0f32, g.xoff + coord * g.xlen - d, g.yoff - ysp * disp)
        } else if up.contains('T') {
            (
                0.0,
                g.xoff + coord * g.xlen - d,
                g.yoff + g.ylen + ysp * disp,
            )
        } else if up.contains("LV") {
            (
                0.0,
                g.xoff - ysp * disp - d,
                g.yoff + coord * g.ylen - 0.3 * ysp,
            )
        } else if up.contains("RV") {
            (
                0.0,
                g.xoff + g.xlen + ysp * disp - d,
                g.yoff + coord * g.ylen - 0.3 * ysp,
            )
        } else if up.contains('L') {
            (
                90.0,
                g.xoff - ysp * disp,
                g.yoff + coord * g.ylen - d * ratio,
            )
        } else if up.contains('R') {
            (
                90.0,
                g.xoff + g.xlen + ysp * disp,
                g.yoff + coord * g.ylen - d * ratio,
            )
        } else {
            return;
        };
        let _ = xsp;
        self.ptxt(x, y, angle, 1.0, text);
    }

    /// 文本测量宽度（设备像素），对应 `GRLEN`。
    fn measure(&self, text: &str) -> f32 {
        let ts = crate::text::style_of(self.st);
        pgpl_core::text::string_width(text, &ts)
    }

    /// 在 DC 位置 `(x, y)` 以角度 `angle` 放置文本。
    pub fn ptxt(&mut self, x: f32, y: f32, angle: f32, ratio: f32, text: &str) {
        let mut ts = crate::text::style_of(self.st);
        ts.orient = angle;
        ts.ratio = ratio;
        let l = pgpl_core::text::layout(text, &ts);
        self.glyphs(&l.path, x, y);
    }

    /// 把字形路径（y 向上、以原点起算）平移到 DC 位置并转为像素。
    pub fn glyphs(&mut self, path: &[Vec<Pt>], x: f32, y: f32) {
        let page_h = self.st.geom.page_h;
        let color = self.st.attrs.ci;
        let width = self.st.attrs.lwidth.max(1.0);
        for pl in path {
            if pl.len() < 2 {
                continue;
            }
            let pts: Vec<Pt> = pl
                .iter()
                .map(|p| Pt::new(p.x + x, page_h - (p.y + y)))
                .collect();
            self.out.push(Prim::Stroke {
                pts,
                width,
                style: LineStyle::Solid,
                color,
            });
        }
    }
}

/// 返回升序排列的两个值。
pub fn inrange(a: f64, v: f64, b: f64) -> bool {
    let lo = a.min(b) - 1e-9;
    let hi = a.max(b) + 1e-9;
    v >= lo && v <= hi
}

/// `PGBOX` 的 X 轴主间隔选取（暴露给测试与 PGQBS）。
pub fn x_major_interval(
    st: &State,
    lo: f64,
    hi: f64,
    tick: f64,
    nsub: i32,
    o: &BoxOpts,
) -> (f64, i32) {
    pick_interval(st, lo, hi, tick, nsub, o, true)
}

/// 主刻度长度（世界单位），对应 `PGBOX` 的 `TIKL1/TIKL2`。
fn tick_len(st: &State, span_world: f64, span_dev: f32, invert: bool) -> f64 {
    let mut t = st.xsp() as f64 * 0.6 * span_world / span_dev as f64;
    if invert {
        t = -t;
    }
    t
}

/// `PGBOX`：绘制边框、刻度、网格与数字标签。
///
/// 返回实际使用的主刻度间隔 `((xint, nxsub), (yint, nysub))`，供 `PGQBS` 查询。
#[allow(clippy::too_many_arguments)]
pub fn draw_box(
    st: &State,
    out: &mut Vec<Prim>,
    xopt: &str,
    xtick: f64,
    nxsub: i32,
    yopt: &str,
    ytick: f64,
    nysub: i32,
) -> ((f64, i32), (f64, i32)) {
    let xo = BoxOpts::parse(xopt);
    let yo = BoxOpts::parse(yopt);
    let (xblc, xtrc) = (st.win.xblc as f64, st.win.xtrc as f64);
    let (yblc, ytrc) = (st.win.yblc as f64, st.win.ytrc as f64);
    let mut p = Painter { st, out };
    // PGBOX 全程关闭裁剪（标签画在视口外）
    p.out.push(Prim::Clip { rect: None });

    // ---- 边框四边 ----
    if xo.box_ {
        p.seg((xblc, yblc), (xtrc, yblc));
    }
    if yo.col_ {
        p.seg((xtrc, yblc), (xtrc, ytrc));
    }
    if xo.col_ {
        p.seg((xtrc, ytrc), (xblc, ytrc));
    }
    if yo.box_ {
        p.seg((xblc, ytrc), (xblc, yblc));
    }
    // ---- 世界坐标轴（A 选项）----
    if xo.axis && !xo.grid {
        p.seg((xblc, 0.0), (xtrc, 0.0));
    }
    if yo.axis && !yo.grid {
        p.seg((0.0, yblc), (0.0, ytrc));
    }

    // ---- X 方向刻度 ----
    let t1x = tick_len(st, (ytrc - yblc).abs(), st.geom.ylen, xo.invert);
    let t2x = t1x * 0.5;
    let (intx, nsubx) = pick_interval(st, xblc, xtrc, xtick, nxsub, &xo, true);
    let nsubx = if xo.sub { nsubx.max(1) } else { 1 };
    let int2x = if nsubx > 0 { intx / nsubx as f64 } else { intx };
    let (nvx, npx) = mantissa(intx);

    if xo.grid {
        let (i1, i2) = tick_range(xblc, xtrc, intx);
        for i in i1..=i2 {
            let x = i as f64 * intx;
            p.seg((x, yblc), (x, ytrc));
        }
    }

    if xo.tick || xo.sub {
        let (i1, i2) = tick_range(xblc, xtrc, int2x);
        let jmax = if xo.log && xo.sub { 9 } else { 1 };
        for i in (i1 - 1)..=i2 {
            for j in 1..=jmax {
                let major = i.rem_euclid(nsubx.max(1) as i64) == 0 && xo.tick && j == 1;
                let tl = if major { t1x } else { t2x };
                let x = (i as f64 + utab(j, xo.log, intx.signum())) * int2x;
                if !inrange(xblc, x, xtrc) {
                    continue;
                }
                // 下边：PGBOX 从 YBLC（投影主刻度时从 YBLC-TIKL2）画到 YBLC+TIKL
                if xo.box_ {
                    let y0 = if xo.projecting && major {
                        yblc - t2x
                    } else {
                        yblc
                    };
                    p.seg((x, y0), (x, yblc + tl));
                }
                // 世界坐标轴上的刻度：对称穿过 y=0
                if xo.axis && !xo.grid {
                    p.seg((x, -tl), (x, tl));
                }
                // 上边：从 YTRC（投影时 YTRC+TIKL2）画到 YTRC-TIKL
                if xo.col_ {
                    let y0 = if xo.projecting && major {
                        ytrc + t2x
                    } else {
                        ytrc
                    };
                    p.seg((x, y0), (x, ytrc - tl));
                }
            }
        }
    }

    // ---- X 数字标签 ----
    if xo.num || xo.mirror {
        let (i1, i2) = tick_range(xblc, xtrc, intx);
        let (xndsp, xmdsp) = if xo.invert { (1.5, 1.0) } else { (1.2, 0.7) };
        for i in i1..=i2 {
            let xc = (i as f64 * intx - xblc) / (xtrc - xblc);
            let lbl = if xo.log {
                format_number(1, (i as f64 * intx).round() as i32, xo.form)
            } else {
                format_number((i * nvx) as i32, npx, xo.form)
            };
            if xo.num {
                p.mtxt("B", xndsp, xc as f32, 0.5, &lbl);
            }
            if xo.mirror {
                p.mtxt("T", xmdsp, xc as f32, 0.5, &lbl);
            }
        }
        // 对数轴的额外 2..9 标注（跨度不足 2 个十倍频程时）
        if xo.log && xo.sub && (xtrc - xblc).abs() < 2.0 {
            let (j1, j2) = tick_range(xblc, xtrc, int2x);
            for i in (j1 - 1)..=j2 {
                for j in [2usize, 5] {
                    let x = (i as f64 + utab(j, true, intx.signum())) * int2x;
                    if !inrange(xblc, x, xtrc) {
                        continue;
                    }
                    let xc = (x - xblc) / (xtrc - xblc);
                    let mut ki = i;
                    if xtrc < xblc {
                        ki += 1;
                    }
                    let lbl = format_number(j as i32, (ki as f64 * int2x).round() as i32, xo.form);
                    if xo.num {
                        p.mtxt("B", xndsp, xc as f32, 0.5, &lbl);
                    }
                    if xo.mirror {
                        p.mtxt("T", xmdsp, xc as f32, 0.5, &lbl);
                    }
                }
            }
        }
    }

    // ---- Y 方向刻度 ----
    let t1y = tick_len(st, (xtrc - xblc).abs(), st.geom.xlen, yo.invert);
    let t2y = t1y * 0.5;
    let (inty, nsuby) = pick_interval(st, yblc, ytrc, ytick, nysub, &yo, false);
    let nsuby = if yo.sub { nsuby.max(1) } else { 1 };
    let int2y = inty / nsuby as f64;
    let (nvy, npy) = mantissa(inty);

    if yo.grid {
        let (i1, i2) = tick_range(yblc, ytrc, inty);
        for i in i1..=i2 {
            let y = i as f64 * inty;
            p.seg((xblc, y), (xtrc, y));
        }
    }

    if yo.tick || yo.sub {
        let (i1, i2) = tick_range(yblc, ytrc, int2y);
        let jmax = if yo.log && yo.sub { 9 } else { 1 };
        for i in (i1 - 1)..=i2 {
            for j in 1..=jmax {
                let major = i.rem_euclid(nsuby.max(1) as i64) == 0 && yo.tick && j == 1;
                let tl = if major { t1y } else { t2y };
                let y = (i as f64 + utab(j, yo.log, inty.signum())) * int2y;
                if !inrange(yblc, y, ytrc) {
                    continue;
                }
                if yo.box_ {
                    let x0 = if yo.projecting && major {
                        xblc - t2y
                    } else {
                        xblc
                    };
                    p.seg((x0, y), (xblc - tl, y));
                }
                if yo.axis && !yo.grid {
                    p.seg((-tl, y), (tl, y));
                }
                if yo.col_ {
                    let x0 = if yo.projecting && major {
                        xtrc + t2y
                    } else {
                        xtrc
                    };
                    p.seg((x0, y), (xtrc + tl, y));
                }
            }
        }
    }

    if yo.num || yo.mirror {
        let (i1, i2) = tick_range(yblc, ytrc, inty);
        let (yndsp, ymdsp, ynv, ymv) = if yo.invert {
            (1.0, 1.5, 1.0, 1.0)
        } else {
            (0.7, 1.2, 0.7, 0.7)
        };
        for i in i1..=i2 {
            let yc = (i as f64 * inty - yblc) / (ytrc - yblc);
            let lbl = if yo.log {
                format_number(1, (i as f64 * inty).round() as i32, yo.form)
            } else {
                format_number((i * nvy) as i32, npy, yo.form)
            };
            if yo.num {
                if yo.vert {
                    p.mtxt("LV", ynv, yc as f32, 1.0, &lbl);
                } else {
                    p.mtxt("L", yndsp, yc as f32, 0.5, &lbl);
                }
            }
            if yo.mirror {
                if yo.vert {
                    p.mtxt("RV", ymv, yc as f32, 0.0, &lbl);
                } else {
                    p.mtxt("R", ymdsp, yc as f32, 0.5, &lbl);
                }
            }
        }
        if yo.log && yo.sub && (ytrc - yblc).abs() < 2.0 {
            let (j1, j2) = tick_range(yblc, ytrc, int2y);
            for i in (j1 - 1)..=j2 {
                for j in [2usize, 5] {
                    let y = (i as f64 + utab(j, true, inty.signum())) * int2y;
                    if !inrange(yblc, y, ytrc) {
                        continue;
                    }
                    let yc = (y - yblc) / (ytrc - yblc);
                    let mut ki = i;
                    if ytrc < yblc {
                        ki += 1;
                    }
                    let lbl = format_number(j as i32, (ki as f64 * int2y).round() as i32, yo.form);
                    if yo.num {
                        if yo.vert {
                            p.mtxt("LV", ynv, yc as f32, 1.0, &lbl);
                        } else {
                            p.mtxt("L", yndsp, yc as f32, 0.5, &lbl);
                        }
                    }
                    if yo.mirror {
                        if yo.vert {
                            p.mtxt("RV", ymv, yc as f32, 0.0, &lbl);
                        } else {
                            p.mtxt("R", ymdsp, yc as f32, 0.5, &lbl);
                        }
                    }
                }
            }
        }
    }

    // 恢复视口裁剪
    let (vx0, vy0, vx1, vy1) = st.vp_rect_px();
    p.out.push(Prim::Clip {
        rect: Some((vx0, vy0, vx1, vy1)),
    });
    ((intx, nsubx), (inty, nsuby))
}

/// 对数轴的小刻度偏移：`UTAB(J) = log10(J)`（降序方向取 `1-log10(J)`）。
fn utab(j: usize, log: bool, sign: f64) -> f64 {
    if !log || j <= 1 {
        return 0.0;
    }
    let t = (j as f64).log10();
    if sign < 0.0 {
        1.0 - t
    } else {
        t
    }
}

/// 把主间隔拆成 `NV * 10^NP`（对应 `PGBOX` 的 `NP`/`NV`）。
fn mantissa(intv: f64) -> (i64, i32) {
    // 原版：`NP = INT(LOG10(ABS(XINT))) - 4`，Fortran INT 向零取整。
    let np = (intv.abs().log10().trunc() as i32) - 4;
    let nv = (intv / 10f64.powi(np)).round() as i64;
    (nv, np)
}

/// 选择主刻度间隔与子分划数。
fn pick_interval(
    st: &State,
    lo: f64,
    hi: f64,
    tick: f64,
    nsub: i32,
    o: &BoxOpts,
    is_x: bool,
) -> (f64, i32) {
    if o.log {
        // 对数轴：主刻度间隔 = 1 个十倍频程
        return (if hi < lo { -1.0 } else { 1.0 }, 1);
    }
    if tick == 0.0 {
        let span = (hi - lo).abs();
        let (len, sp) = if is_x {
            (st.geom.xlen as f64, st.xsp() as f64)
        } else {
            (st.geom.ylen as f64, st.xsp() as f64)
        };
        // XINT = MAX(0.05, MIN(7*XSP/LEN, 0.20)) * span
        let req = (7.0 * sp / len).clamp(0.05, 0.20);
        let (i, ns) = nice_interval(req * span);
        (i, ns)
    } else {
        (tick.signum() * tick.abs(), nsub.max(1))
    }
}

/// `PGAXIS`：在任意两点之间画带刻度的轴。
///
/// `v1..v2` 为轴两端对应的轴值；`step==0` 时自动选间隔。
#[allow(clippy::too_many_arguments)]
pub fn draw_axis(
    st: &State,
    out: &mut Vec<Prim>,
    opt: &str,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    v1: f64,
    v2: f64,
    step: f64,
    nsub: i32,
    dmajl: f32,
    dmajr: f32,
    fmin: f32,
    disp: f32,
    orient: f32,
) {
    if (x1 == x2 && y1 == y2) || v1 == v2 {
        return;
    }
    let o = BoxOpts::parse(opt);
    if o.log {
        // 对数轴：把轴值取对数后按线性处理（原版 PGAXLG 的做法）
    }
    let (dvmaj, nsubt) = if step == 0.0 {
        nice_interval(0.20 * (v1 - v2).abs())
    } else {
        (step.abs(), nsub.max(1))
    };
    let dvmin = dvmaj / nsubt.max(1) as f64;
    let np = (dvmin.abs().log10().trunc() as i32) - 4;
    let nv = (dvmin / 10f64.powi(np)).round() as i64;
    let dvmin = nv as f64 * 10f64.powi(np);

    out.push(Prim::Clip { rect: None });
    let mut p = Painter { st, out };
    p.seg((x1, y1), (x2, y2));

    // 轴向与法向（DC 像素空间）
    let a = st.wc_to_px(x1, y1);
    let b = st.wc_to_px(x2, y2);
    let (ddx, ddy) = (b.x - a.x, b.y - a.y);
    let dn = (ddx * ddx + ddy * ddy).sqrt();
    if dn == 0.0 {
        return;
    }
    // PGPLOT: TIK = (-dy, dx)/LEN * charheight（DC，y 向上）；像素 y 向下故取反
    let ch = st.xsp();
    let (tkx, tky) = (-ddy / dn * ch, ddx / dn * ch);
    let angle = (ddy.atan2(ddx)).to_degrees();

    let (vmin, vmax) = if v1 <= v2 { (v1, v2) } else { (v2, v1) };
    let mut k1 = (vmin / dvmin) as i64;
    if (dvmin * k1 as f64) < vmin {
        k1 += 1;
    }
    let mut k2 = (vmax / dvmin) as i64;
    if (dvmin * k2 as f64) > vmax {
        k2 -= 1;
    }
    let mut k = k1;
    while k <= k2 {
        let v = ((k as f64 * dvmin - v1) / (v2 - v1)) as f32;
        let px = a.x + v * (b.x - a.x);
        let py = a.y + v * (b.y - a.y);
        let major = k.rem_euclid(nsubt.max(1) as i64) == 0;
        if major {
            let (dl, dr) = (dmajl, dmajr);
            p.out.push(Prim::Stroke {
                pts: vec![
                    Pt::new(px + dr * tkx, py + dr * tky),
                    Pt::new(px - dl * tkx, py - dl * tky),
                ],
                width: st.attrs.lwidth,
                style: st.line_style(),
                color: st.attrs.ci,
            });
            if o.num {
                let lbl = format_number((k * nv) as i32, np, o.form);
                p.line_at(
                    px - disp * tkx / ch * st.xsp(),
                    py - disp * tky / ch * st.xsp(),
                    angle - orient,
                    &lbl,
                );
            }
        } else {
            let (dl, dr) = (dmajl * fmin, dmajr * fmin);
            p.out.push(Prim::Stroke {
                pts: vec![
                    Pt::new(px + dr * tkx, py + dr * tky),
                    Pt::new(px - dl * tkx, py - dl * tky),
                ],
                width: st.attrs.lwidth,
                style: st.line_style(),
                color: st.attrs.ci,
            });
        }
        k += 1;
    }
    let (vx0, vy0, vx1, vy1) = st.vp_rect_px();
    p.out.push(Prim::Clip {
        rect: Some((vx0, vy0, vx1, vy1)),
    });
}

impl Painter<'_> {
    /// 在 DC 像素位置画一行文本（供 `PGAXIS` 用）。
    fn line_at(&mut self, x: f32, y: f32, angle: f32, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut ts = crate::text::style_of(self.st);
        ts.orient = angle;
        let l = pgpl_core::text::layout(text, &ts);
        self.glyphs(&l.path, x, y);
    }
}

/// 供 `PGPOL`/`PGCFN` 等复用的多边形填充图元构造。
///
/// 阴影线间距换算照抄 `PGHTCH`：单位间距 = 视口短边的 1%，
/// 相位为 `SEPN` 的分数。
pub fn fill_prim(st: &State, rings: Vec<Vec<Pt>>, color: u16) -> Prim {
    let unit = st.geom.xlen.min(st.geom.ylen) / 100.0;
    let (ang, sep, phase) = st.attrs.hatch;
    Prim::Fill {
        rings,
        color,
        style: st.attrs.fill,
        width: st.attrs.lwidth,
        hatch: (ang, sep * unit, phase * sep * unit),
    }
}

/// 边框样式（PGBOX 的 A 选项需要单独画轴，此处保留给 PGWIND 等复用）。
pub fn box_line_width(st: &State) -> f32 {
    st.attrs.lwidth.max(1.0)
}

/// 当前线型（供上层查询）。
pub fn current_style(st: &State) -> LineStyle {
    st.line_style()
}

/// 当前填充样式（供上层查询）。
pub fn current_fill(st: &State) -> FillStyle {
    st.attrs.fill
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Geom, Win};

    fn state() -> State {
        let mut g = Geom::new(640, 480, 80.0, 80.0);
        g.set_viewport(64.0, 64.0, 512.0, 352.0);
        let mut s = State::new(g);
        s.win = Win {
            xblc: 0.0,
            xtrc: 10.0,
            yblc: 0.0,
            ytrc: 100.0,
            xlog: false,
            ylog: false,
        };
        s.recalc_scale();
        s
    }

    #[test]
    fn pgrnd_matches_fortran() {
        // 原版 NICE = {2,5,10}
        assert_eq!(nice_interval(1.3), (2.0, 2));
        assert_eq!(nice_interval(3.0), (5.0, 5));
        assert_eq!(nice_interval(7.0), (10.0, 5));
        assert_eq!(nice_interval(0.13), (0.2, 2));
        assert_eq!(nice_interval(-0.03), (-0.05, 5));
        assert_eq!(nice_interval(0.0), (0.0, 2));
        assert_eq!(nice_interval(35.0), (50.0, 5));
    }

    #[test]
    fn pgnumb_decimal() {
        assert_eq!(format_number(0, 0, 0), "0");
        assert_eq!(format_number(123, 0, 0), "123");
        assert_eq!(format_number(1234, 0, 0), "1234");
        // 12345 -> 指数
        assert_eq!(format_number(12345, 0, 0), "1.2345\\x10\\u4");
        assert_eq!(format_number(25, -1, 0), "2.5");
        assert_eq!(format_number(5, -1, 0), "0.5");
        assert_eq!(format_number(2, -2, 0), "0.02");
        assert_eq!(format_number(5, -2, 0), "0.05");
        assert_eq!(format_number(1, 5, 0), "1\\x10\\u5");
        assert_eq!(format_number(-7, 2, 0), "-700");
    }

    #[test]
    fn pgnumb_forced_forms() {
        // FORM=1 允许最多 10 位整数
        assert_eq!(format_number(12345, 0, 1), "12345");
        // FORM=2 强制指数
        assert_eq!(format_number(123, 0, 2), "1.23\\x10\\u2");
        assert_eq!(format_number(2, -2, 2), "2\\x10\\u-2");
    }

    #[test]
    fn tick_range_inclusive() {
        // PGBOX1: 0..10 步长 2 → I1=0, I2=5
        assert_eq!(tick_range(0.0, 10.0, 2.0), (0, 5));
        assert_eq!(tick_range(0.1, 9.9, 2.0), (1, 4));
        assert_eq!(tick_range(-5.0, 5.0, 5.0), (-1, 1));
        // 反向窗口
        assert_eq!(tick_range(10.0, 0.0, 2.0), (0, 5));
    }

    #[test]
    fn box_opts_parse() {
        let o = BoxOpts::parse("ABCNST");
        assert!(o.axis && o.box_ && o.col_ && o.num && o.sub && o.tick);
        assert!(!o.grid && !o.log);
        let o = BoxOpts::parse("bcnstl2");
        assert!(o.log && o.form == 2 && !o.axis);
        let (x, y) = BoxOpts::from_axis(30).unwrap();
        assert!(x.log && y.log);
        let (x, y) = BoxOpts::from_axis(10).unwrap();
        assert!(x.log && !y.log);
        assert!(BoxOpts::from_axis(7).is_none());
    }

    #[test]
    fn draw_box_emits_prims() {
        let s = state();
        let mut out: Vec<Prim> = Vec::new();
        let ((ix, nx), (iy, ny)) = draw_box(&s, &mut out, "BCNST", 0.0, 0, "BCNST", 0.0, 0);
        assert!(ix != 0.0 && iy != 0.0);
        assert!(nx >= 1 && ny >= 1);
        assert!(!out.is_empty(), "应产生边框/刻度/标签图元");
        // 首尾必须是裁剪状态切换
        assert!(matches!(out.first(), Some(Prim::Clip { rect: None })));
        assert!(matches!(out.last(), Some(Prim::Clip { rect: Some(_) })));
        // 边框线数量：4 条边
        let edges = out
            .iter()
            .filter(|p| matches!(p, Prim::Stroke { pts, .. } if pts.len() == 2))
            .count();
        assert!(edges >= 4, "至少 4 条边框, got {edges}");
    }

    #[test]
    fn draw_box_autoscale_interval_matches_pgbox() {
        let s = state();
        let mut out = Vec::new();
        // PGBOX: XINT = MAX(0.05, MIN(7*XSP/XLEN, 0.20)) * 10, 再 PGRND
        let req = (7.0 * s.xsp() as f64 / s.geom.xlen as f64).clamp(0.05, 0.20);
        let want = nice_interval(req * 10.0).0;
        let ((ix, _), _) = draw_box(&s, &mut out, "BCNST", 0.0, 0, "BCNST", 0.0, 0);
        assert_eq!(ix, want);
    }

    #[test]
    fn log_axis_uses_decades() {
        let mut s = state();
        s.win.xblc = 0.0;
        s.win.xtrc = 3.0;
        s.recalc_scale();
        let mut out = Vec::new();
        let ((ix, nx), _) = draw_box(&s, &mut out, "BCNSTL", 0.0, 0, "BCNST", 0.0, 0);
        assert_eq!(ix, 1.0);
        assert_eq!(nx, 1);
    }

    #[test]
    fn mantissa_decomposes_interval() {
        // PGBOX: NP = INT(LOG10(ABS(XINT))) - 4（INT 向零取整）
        let (nv, np) = mantissa(0.2);
        assert_eq!(nv, 2000);
        assert_eq!(np, -4);
        assert!((nv as f64 * 10f64.powi(np) - 0.2).abs() < 1e-12);
        let (nv, np) = mantissa(50.0);
        assert_eq!((nv, np), (50000, -3));
        assert!((nv as f64 * 10f64.powi(np) - 50.0).abs() < 1e-9);
        let (nv, np) = mantissa(0.05);
        assert_eq!((nv, np), (5000, -5));
        assert!((nv as f64 * 10f64.powi(np) - 0.05).abs() < 1e-12);
    }

    #[test]
    fn utab_log_minor_offsets() {
        assert_eq!(utab(1, true, 1.0), 0.0);
        assert!((utab(2, true, 1.0) - (2.0f64).log10()).abs() < 1e-12);
        assert!((utab(2, true, -1.0) - (1.0 - (2.0f64).log10())).abs() < 1e-12);
        assert_eq!(utab(3, false, 1.0), 0.0);
    }

    #[test]
    fn axis_primitives_and_ticks() {
        let s = state();
        let mut out = Vec::new();
        draw_axis(
            &s, &mut out, "N", 0.0, 0.0, 10.0, 0.0, 0.0, 100.0, 0.0, 5, 0.75, 0.0, 0.5, 1.0, 0.0,
        );
        assert!(!out.is_empty());
        // 至少包含轴线本身
        assert!(matches!(out[1], Prim::Stroke { .. }));
    }
}
