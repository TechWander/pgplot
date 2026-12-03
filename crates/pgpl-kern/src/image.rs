//! 等值线与图像族：`PGCONT`/`PGCONS`/`PGCONB`/`PGCONF`/`PGCONL`/`PGVECT`/
//! `PGIMAG`/`PGGRAY`/`PGWEDG`/`PGHI2D`/`PGRNGE`。
//!
//! # 下标与变换约定
//!
//! 与原版一致：数组按 Fortran 列主序存放，`A(I,J)` 位于
//! `(J-1)*IDIM + (I-1)`，`I`/`J` 为 1-based。网格坐标到世界坐标的变换为
//!
//! ```text
//! X = TR[0] + TR[1]*I + TR[2]*J
//! Y = TR[3] + TR[4]*I + TR[5]*J
//! ```
//!
//! # 算法对应关系
//!
//! | Rust | 原版 |
//! |---|---|
//! | [`PlotDevice::cont`] | `PGCONT` → `PGCONX` → `PGCNSC`/`PGCN01` |
//! | [`PlotDevice::cons`] / [`PlotDevice::conb`] | `PGCONS`/`PGCONB`（逐单元，鞍点 8 邻域表决） |
//! | [`PlotDevice::conf`] | `PGCONF`（区间逐单元多边形填充） |
//! | [`PlotDevice::conl`] | `PGCONL` + `PGCL`（沿已跟踪折线插标签） |
//! | [`PlotDevice::imag`] / [`PlotDevice::gray`] | `PGIMAG`/`PGGRAY` → `GRIMG0` |

use pgpl_core::color::ColorMap;
use pgpl_core::geom::Rect;
use pgpl_core::image::Image;
use std::sync::Arc;

use crate::device::PlotDevice;
use crate::driver::Driver;

/// `PGRNGE`：由数据范围 `(x1, x2)` 选出一组宽松的轴限值。
///
/// 两端各留出 10% 余量，但不会把 0 排除在数据之外时又越过 0。
pub fn rnge(x1: f64, x2: f64) -> (f64, f64) {
    let d = 0.1 * (x2 - x1);
    let mut xlo = x1 - d;
    let mut xhi = x2 + d;
    if xlo < 0.0 && x1 >= 0.0 {
        xlo = 0.0;
    }
    if xhi > 0.0 && x2 <= 0.0 {
        xhi = 0.0;
    }
    (xlo, xhi)
}

/// `PGCONT`/`PGCONX` 的面板上限（原版 `MAXEMX`/`MAXEMY`）。
const MAXEM: i32 = 100;

/// 单元格边序号 → 顶点位移（对应原版 `IDELT`，1-based 的 `ICORN`/`ICORN+1`）。
const IDELT: [i32; 6] = [0, -1, -1, 0, 0, -1];
/// 鞍点判据用的 8 个邻域偏移（对应原版 `IOFF`/`JOFF`）。
const IOFF: [i32; 8] = [-2, -2, -1, -1, 0, 0, 1, 1];
const JOFF: [i32; 8] = [0, -1, -2, 1, -2, 1, -1, 0];

/// 列主序数组访问，`i`/`j` 为 1-based。
#[inline]
fn cav(a: &[f32], idim: usize, i: i32, j: i32) -> f64 {
    a[(j as usize - 1) * idim + (i as usize - 1)] as f64
}

/// 网格坐标 → 世界坐标。
#[inline]
fn gtr(tr: &[f64; 6], x: f64, y: f64) -> (f64, f64) {
    (tr[0] + tr[1] * x + tr[2] * y, tr[3] + tr[4] * x + tr[5] * y)
}

/// 校验索引范围与数组长度。`strict` 对应等值线要求的 `I1 < I2`。
#[allow(clippy::too_many_arguments)]
fn check_grid(
    a_len: usize,
    idim: i32,
    jdim: i32,
    i1: i32,
    i2: i32,
    j1: i32,
    j2: i32,
    strict: bool,
) -> bool {
    if i1 < 1 || i2 > idim || j1 < 1 || j2 > jdim || idim < 1 || jdim < 1 {
        return false;
    }
    if strict {
        if i1 >= i2 || j1 >= j2 {
            return false;
        }
    } else if i1 > i2 || j1 > j2 {
        return false;
    }
    a_len >= (j2 as usize - 1) * idim as usize + i2 as usize
}

/// 单元格边上的交点（网格坐标）。`k`：0=左、1=下、2=右、3=上。
///
/// `i`/`j` 是原版的 1-based **右上角**指标，即单元格覆盖
/// `[i-1, i] x [j-1, j]`。
#[inline]
fn edge_point(i: i32, j: i32, k: usize, delta: f64) -> (f64, f64) {
    if k == 0 || k == 2 {
        // 原版 label 60：x 取整、y 插值
        let x = i as f64 + IDELT[k + 1] as f64;
        let y = j as f64 + IDELT[k] as f64 + delta * (IDELT[k + 1] - IDELT[k]) as f64;
        (x, y)
    } else {
        // 原版 label 70：x 插值、y 取整
        let x = i as f64 + IDELT[k + 1] as f64 + delta * (IDELT[k + 2] - IDELT[k + 1]) as f64;
        let y = j as f64 + IDELT[k] as f64;
        (x, y)
    }
}

/// 水平线段的线性插值参数；端点等值时返回 0（防御性，正常不会发生）。
#[inline]
fn lerp(z0: f64, z1: f64, z2: f64) -> f64 {
    if z2 == z1 {
        0.0
    } else {
        (z0 - z1) / (z2 - z1)
    }
}

/// 逐单元扫描，返回**网格坐标**下的等值线段（`PGCONS`/`PGCONB`）。
///
/// `blank` 为 `Some(v)` 时启用 `PGCONB` 的空白语义：任一角点等于 `v`
/// 的单元格跳过，鞍点表决也忽略等于 `v` 的邻点。
#[allow(clippy::too_many_arguments)]
fn cell_segments(
    a: &[f32],
    idim: usize,
    i1: i32,
    i2: i32,
    j1: i32,
    j2: i32,
    levels: &[f32],
    blank: Option<f32>,
) -> Vec<((f64, f64), (f64, f64))> {
    let mut out = Vec::new();
    for j in (j1 + 1)..=(j2) {
        for i in (i1 + 1)..=(i2) {
            // DVAL(1..4) = 左上、左下、右下、右上（沿边顺时针）
            let d = [
                cav(a, idim, i - 1, j),
                cav(a, idim, i - 1, j - 1),
                cav(a, idim, i, j - 1),
                cav(a, idim, i, j),
            ];
            if let Some(b) = blank {
                if d.iter().any(|v| *v as f32 == b) {
                    continue;
                }
            }
            for &level in &levels[..levels.len().min(i32::MAX as usize)] {
                let ctr = level as f64;
                let mut pts: [(f64, f64); 4] = [(0.0, 0.0); 4];
                let mut npt = 0usize;
                for k in 0..4 {
                    let d0 = d[k];
                    let d1 = d[(k + 1) % 4];
                    let below = d0 < ctr && d1 < ctr;
                    let above = d0 >= ctr && d1 >= ctr;
                    if below || above {
                        continue;
                    }
                    let delta = (ctr - d0) / (d1 - d0);
                    pts[npt] = edge_point(i, j, k, delta);
                    npt += 1;
                    if npt == 4 {
                        break;
                    }
                }
                match npt {
                    2 => out.push((pts[0], pts[1])),
                    4 => {
                        // 鞍点：用紧邻 8 个网格点的多数表决决定连接方式
                        let (mut itot, mut ilo) = (0i32, 0i32);
                        for k in 0..8 {
                            let it = i + IOFF[k];
                            let jt = j + JOFF[k];
                            if it < i1 || it > i2 || jt < j1 || jt > j2 {
                                continue;
                            }
                            let v = cav(a, idim, it, jt);
                            if let Some(b) = blank {
                                if v as f32 == b {
                                    continue;
                                }
                            }
                            itot += 1;
                            if v < ctr {
                                ilo += 1;
                            }
                        }
                        // 原版 ITOT/2 为整数除法
                        let ienc = if ilo < itot / 2 { -1 } else { 1 };
                        let first_pair = (ienc < 0 && d[0] < ctr) || (ienc > 0 && d[0] >= ctr);
                        if first_pair {
                            out.push((pts[0], pts[1]));
                            out.push((pts[2], pts[3]));
                        } else {
                            out.push((pts[0], pts[3]));
                            out.push((pts[2], pts[1]));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------- 连续跟踪

/// 跟踪标志：`[ii + jj*nx] = (右侧边有交点, 上侧边有交点)`。
struct Flags {
    nx: i32,
    ny: i32,
    v: Vec<[bool; 2]>,
}

impl Flags {
    fn new(nx: i32, ny: i32) -> Flags {
        Flags {
            nx,
            ny,
            v: vec![[false; 2]; (nx as usize) * (ny as usize)],
        }
    }

    #[inline]
    fn get(&self, ii: i32, jj: i32, k: usize) -> bool {
        if ii < 0 || jj < 0 || ii >= self.nx || jj >= self.ny {
            return false;
        }
        self.v[(jj * self.nx + ii) as usize][k]
    }

    #[inline]
    fn set(&mut self, ii: i32, jj: i32, k: usize, on: bool) {
        if ii < 0 || jj < 0 || ii >= self.nx || jj >= self.ny {
            return;
        }
        self.v[(jj * self.nx + ii) as usize][k] = on;
    }
}

/// `PGCNSC` 的方向常量。
const UP: i32 = 1;
const DOWN: i32 = 2;
const LEFT: i32 = 3;
const RIGHT: i32 = 4;

/// `RANGE(P,P1,P2)`：水平线 `P` 是否穿过两端点值为 `P1`/`P2` 的线段。
///
/// 端点等值时不算穿过，避免同一交点被两个方向重复使用。
#[inline]
fn crosses(p: f64, p1: f64, p2: f64) -> bool {
    p > p1.min(p2) && p <= p1.max(p2) && p1 != p2
}

/// 跟踪一个面板内的全部等值线（对应 `PGCNSC` + `PGCN01`）。
///
/// 返回折线集合，坐标为**网格坐标**（1-based 的 `I`/`J` 浮点值），
/// 由调用方套用 `TR` 变换。
fn trace_panel(
    a: &[f32],
    idim: usize,
    ia: i32,
    ib: i32,
    ja: i32,
    jb: i32,
    z0: f64,
) -> Vec<Vec<(f64, f64)>> {
    let nx = ib - ia + 1;
    let ny = jb - ja + 1;
    let mut f = Flags::new(nx, ny);
    // 初始化交点标志
    for i in ia..=ib {
        let ii = i - ia;
        for j in ja..=jb {
            let jj = j - ja;
            let z1 = cav(a, idim, i, j);
            if i < ib && crosses(z0, z1, cav(a, idim, i + 1, j)) {
                f.set(ii, jj, 0, true);
            }
            if j < jb && crosses(z0, z1, cav(a, idim, i, j + 1)) {
                f.set(ii, jj, 1, true);
            }
        }
    }

    let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
    // 四条边上的开放等值线起点；约定「高地留在左侧」使等值线绕极大值逆时针
    let j = ja;
    for i in ia..ib {
        if f.get(i - ia, 0, 0) && cav(a, idim, i, j) > cav(a, idim, i + 1, j) {
            out.push(trace_one(a, idim, ia, ib, ja, jb, z0, &mut f, i, j, UP));
        }
    }
    let i = ib;
    for j in ja..jb {
        if f.get(nx - 1, j - ja, 1) && cav(a, idim, i, j) > cav(a, idim, i, j + 1) {
            out.push(trace_one(a, idim, ia, ib, ja, jb, z0, &mut f, i, j, LEFT));
        }
    }
    let j = jb;
    for i in (ia..ib).rev() {
        if f.get(i - ia, ny - 1, 0) && cav(a, idim, i + 1, j) > cav(a, idim, i, j) {
            out.push(trace_one(a, idim, ia, ib, ja, jb, z0, &mut f, i, j, DOWN));
        }
    }
    let i = ia;
    for j in (ja..jb).rev() {
        if f.get(0, j - ja, 1) && cav(a, idim, i, j + 1) > cav(a, idim, i, j) {
            out.push(trace_one(a, idim, ia, ib, ja, jb, z0, &mut f, i, j, RIGHT));
        }
    }
    // 剩余的交点必然属于闭合等值线
    for i in (ia + 1)..(ib) {
        for j in (ja + 1)..(jb) {
            if f.get(i - ia, j - ja, 0) {
                let dir = if cav(a, idim, i + 1, j) > cav(a, idim, i, j) {
                    DOWN
                } else {
                    UP
                };
                out.push(trace_one(a, idim, ia, ib, ja, jb, z0, &mut f, i, j, dir));
            }
        }
    }
    out
}

/// `PGCN01`：从给定起点沿等值线走到数组边界或回到起点。
#[allow(clippy::too_many_arguments)]
fn trace_one(
    a: &[f32],
    idim: usize,
    ia: i32,
    ib: i32,
    ja: i32,
    jb: i32,
    z0: f64,
    f: &mut Flags,
    is: i32,
    js: i32,
    sdir: i32,
) -> Vec<(f64, f64)> {
    let mut i = is;
    let mut j = js;
    let mut dir = sdir;
    // 起点：位于穿过 (I,J) 的那条网格线上
    let (mut x, mut y) = if dir == UP || dir == DOWN {
        (
            i as f64 + lerp(z0, cav(a, idim, i, j), cav(a, idim, i + 1, j)),
            j as f64,
        )
    } else {
        (
            i as f64,
            j as f64 + lerp(z0, cav(a, idim, i, j), cav(a, idim, i, j + 1)),
        )
    };
    let mut out = vec![(x, y)];
    let (sx, sy) = (x, y);
    loop {
        let ii = i - ia;
        let jj = j - ja;
        // vertical = 走到 200 号语句（交点在竖直网格线上），
        // horizontal = 250 号（交点在水平网格线上）
        let vertical = match dir {
            UP => {
                f.set(ii, jj, 0, false);
                if j == jb {
                    return out;
                } else if f.get(ii, jj, 1) {
                    dir = LEFT;
                    true
                } else if f.get(ii + 1, jj, 1) {
                    dir = RIGHT;
                    i += 1;
                    true
                } else if f.get(ii, jj + 1, 0) {
                    j += 1;
                    false
                } else {
                    out.push((sx, sy));
                    return out;
                }
            }
            DOWN => {
                f.set(ii, jj, 0, false);
                if j == ja {
                    return out;
                } else if f.get(ii + 1, jj - 1, 1) {
                    dir = RIGHT;
                    i += 1;
                    j -= 1;
                    true
                } else if f.get(ii, jj - 1, 1) {
                    dir = LEFT;
                    j -= 1;
                    true
                } else if f.get(ii, jj - 1, 0) {
                    j -= 1;
                    false
                } else {
                    out.push((sx, sy));
                    return out;
                }
            }
            LEFT => {
                f.set(ii, jj, 1, false);
                if i == ia {
                    return out;
                } else if f.get(ii - 1, jj, 0) {
                    dir = DOWN;
                    i -= 1;
                    false
                } else if f.get(ii - 1, jj + 1, 0) {
                    dir = UP;
                    i -= 1;
                    j += 1;
                    false
                } else if f.get(ii - 1, jj, 1) {
                    i -= 1;
                    true
                } else {
                    out.push((sx, sy));
                    return out;
                }
            }
            _ => {
                f.set(ii, jj, 1, false);
                if i == ib {
                    return out;
                } else if f.get(ii, jj + 1, 0) {
                    dir = UP;
                    j += 1;
                    false
                } else if f.get(ii, jj, 0) {
                    dir = DOWN;
                    false
                } else if f.get(ii + 1, jj, 1) {
                    i += 1;
                    true
                } else {
                    out.push((sx, sy));
                    return out;
                }
            }
        };
        if vertical {
            x = i as f64;
            y = j as f64 + lerp(z0, cav(a, idim, i, j), cav(a, idim, i, j + 1));
        } else {
            x = i as f64 + lerp(z0, cav(a, idim, i, j), cav(a, idim, i + 1, j));
            y = j as f64;
        }
        out.push((x, y));
    }
}

/// 世界坐标点序列 → 一次 `PGMOVE` + `PGLINE`。
fn stroke_wc<D: Driver>(pg: &mut PlotDevice<D>, pts: &[(f64, f64)]) {
    if pts.len() < 2 {
        return;
    }
    let xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
    let ys: Vec<f64> = pts.iter().map(|p| p.1).collect();
    pg.move_to(xs[0], ys[0], false);
    pg.line(&xs[1..], &ys[1..], false);
}

// ---------------------------------------------------------------- 实现

impl<D: Driver> PlotDevice<D> {
    /// `PGCONS`：逐单元画等值线（不做等值线跟踪，因此线条不连成串）。
    ///
    /// 水平取自 `c[0..|nc|]`；`nc` 的符号在此例程中**无意义**（原版
    /// 只是为了与 [`PlotDevice::cont`] 的接口保持一致才取绝对值）。
    /// 需要「首值 + 增量」的自动序列时，先用 [`levels_auto`] 生成。
    #[allow(clippy::too_many_arguments)]
    pub fn cons(
        &mut self,
        a: &[f32],
        idim: i32,
        jdim: i32,
        i1: i32,
        i2: i32,
        j1: i32,
        j2: i32,
        c: &[f32],
        nc: i32,
        tr: &[f64; 6],
    ) -> bool {
        self.cons_impl(a, idim, jdim, i1, i2, j1, j2, c, nc, tr, None)
    }

    /// `PGCONB`：带空白值（`blank`）的逐单元等值线。
    #[allow(clippy::too_many_arguments)]
    pub fn conb(
        &mut self,
        a: &[f32],
        idim: i32,
        jdim: i32,
        i1: i32,
        i2: i32,
        j1: i32,
        j2: i32,
        c: &[f32],
        nc: i32,
        tr: &[f64; 6],
        blank: f32,
    ) -> bool {
        self.cons_impl(a, idim, jdim, i1, i2, j1, j2, c, nc, tr, Some(blank))
    }

    #[allow(clippy::too_many_arguments)]
    fn cons_impl(
        &mut self,
        a: &[f32],
        idim: i32,
        jdim: i32,
        i1: i32,
        i2: i32,
        j1: i32,
        j2: i32,
        c: &[f32],
        nc: i32,
        tr: &[f64; 6],
        blank: Option<f32>,
    ) -> bool {
        if !check_grid(a.len(), idim, jdim, i1, i2, j1, j2, true) {
            return false;
        }
        if nc == 0 {
            return true;
        }
        let n = (nc.unsigned_abs()) as usize;
        if c.len() < n {
            self.warn("PGCONS: contour level array too short");
            return false;
        }
        self.buffer_on();
        for seg in cell_segments(a, idim as usize, i1, i2, j1, j2, &c[..n], blank) {
            let a1 = gtr(tr, seg.0 .0, seg.0 .1);
            let a2 = gtr(tr, seg.1 .0, seg.1 .1);
            self.move_to(a1.0, a1.1, false);
            self.draw_to(a2.0, a2.1, false);
        }
        self.buffer_off();
        true
    }

    /// `PGCONT`：等值线（沿等值线连续跟踪，线型按正负自动切换）。
    ///
    /// `nc > 0`：正值实线、负值虚线；`nc < 0`：一律沿用当前线型。
    #[allow(clippy::too_many_arguments)]
    pub fn cont(
        &mut self,
        a: &[f32],
        idim: i32,
        jdim: i32,
        i1: i32,
        i2: i32,
        j1: i32,
        j2: i32,
        c: &[f32],
        nc: i32,
        tr: &[f64; 6],
    ) -> bool {
        if !check_grid(a.len(), idim, jdim, i1, i2, j1, j2, true) {
            self.warn("PGCONX: invalid range I1:I2, J1:J2");
            return false;
        }
        if nc == 0 {
            return true;
        }
        let n = nc.unsigned_abs() as usize;
        if c.len() < n {
            self.warn("PGCONT: contour level array too short");
            return false;
        }
        let style = nc > 0;
        let ls = self.qls();
        self.buffer_on();
        // 分块（每块不超过 100x100 个网格点）后逐块跟踪
        let nnx = i2 - i1 + 1;
        let nny = j2 - j1 + 1;
        let kx = ((nnx + MAXEM - 2) / (MAXEM - 1)).max(1);
        let ky = ((nny + MAXEM - 2) / (MAXEM - 1)).max(1);
        let px = (nnx + kx - 1) / kx;
        let py = (nny + ky - 1) / ky;
        for ki in 1..=kx {
            let ia = i1 + (ki - 1) * px;
            let ib = i2.min(ia + px);
            for kj in 1..=ky {
                let ja = j1 + (kj - 1) * py;
                let jb = j2.min(ja + py);
                if style {
                    self.sls(1);
                }
                for level in &c[..n] {
                    let z0 = *level as f64;
                    if style && z0 < 0.0 {
                        self.sls(2);
                    }
                    for line in trace_panel(a, idim as usize, ia, ib, ja, jb, z0) {
                        let wc: Vec<(f64, f64)> = line.iter().map(|p| gtr(tr, p.0, p.1)).collect();
                        stroke_wc(self, &wc);
                    }
                    if style {
                        self.sls(1);
                    }
                }
            }
        }
        self.sls(ls);
        self.buffer_off();
        true
    }

    /// `PGCONL`：为 [`PlotDevice::cont`] 画过的某条等值线加标签。
    ///
    /// 沿等值线累计线段数，第 `minint` 段落第一个标签，其后每 `intval`
    /// 段一个。标签不透明（文本背景色临时置 0），字向朝上坡方向。
    #[allow(clippy::too_many_arguments)]
    pub fn conl(
        &mut self,
        a: &[f32],
        idim: i32,
        jdim: i32,
        i1: i32,
        i2: i32,
        j1: i32,
        j2: i32,
        c: f32,
        tr: &[f64; 6],
        label: &str,
        intval: i32,
        minint: i32,
    ) -> bool {
        if !check_grid(a.len(), idim, jdim, i1, i2, j1, j2, true) {
            self.warn("PGCONX: invalid range I1:I2, J1:J2");
            return false;
        }
        if intval < 1 {
            return false;
        }
        let label = label.trim();
        if label.is_empty() {
            return false;
        }
        let z0 = c as f64;
        let nnx = i2 - i1 + 1;
        let nny = j2 - j1 + 1;
        let kx = ((nnx + MAXEM - 2) / (MAXEM - 1)).max(1);
        let ky = ((nny + MAXEM - 2) / (MAXEM - 1)).max(1);
        let px = (nnx + kx - 1) / kx;
        let py = (nny + ky - 1) / ky;
        let tb = self.qtbg();
        self.buffer_on();
        self.stbg(0);
        for ki in 1..=kx {
            let ia = i1 + (ki - 1) * px;
            let ib = i2.min(ia + px);
            for kj in 1..=ky {
                let ja = j1 + (kj - 1) * py;
                let jb = j2.min(ja + py);
                for line in trace_panel(a, idim as usize, ia, ib, ja, jb, z0) {
                    self.label_contour(&line, tr, label, intval, minint);
                }
            }
        }
        self.stbg(tb);
        self.buffer_off();
        true
    }

    /// `PGCL`：沿一条已跟踪的网格折线按间隔放置标签。
    fn label_contour(
        &mut self,
        pts: &[(f64, f64)],
        tr: &[f64; 6],
        label: &str,
        intval: i32,
        minint: i32,
    ) {
        let (xl, xr, yb, yt) = self.qwin();
        if xr == xl || yt == yb {
            return;
        }
        // PGQVP(1)：视口的英寸边界，用于把世界增量换算成屏幕增量
        let (xv1, xv2, yv1, yv2) = self.qvp_units(1);
        let dindx = (xv2 - xv1) / (xr - xl);
        let dindy = (yv2 - yv1) / (yt - yb);
        let mut count = 0i32;
        for w in pts.windows(2) {
            count = (count + 1) % intval;
            if count != minint {
                continue;
            }
            let p = gtr(tr, w[0].0, w[0].1);
            let q = gtr(tr, w[1].0, w[1].1);
            let (xc, yc) = ((p.0 + q.0) * 0.5, (p.1 + q.1) * 0.5);
            let mut angle = 0.0f64;
            if (q.1 - p.1) != 0.0 || (q.0 - p.0) != 0.0 {
                // 原版写的就是 57.3*ATAN2(弧度)，即取弧转度近似
                angle = 57.3 * ((q.1 - p.1) * dindy).atan2((q.0 - p.0) * dindx);
            }
            let xn = (xc - xl) / (xr - xl);
            let yn = (yc - yb) / (yt - yb);
            if !(0.0..=1.0).contains(&xn) || !(0.0..=1.0).contains(&yn) {
                continue;
            }
            // 让标签包围盒中心正好落在 (xc, yc)
            let r = self.qtext(xc, yc, angle as f32, 0.5, label);
            let center = self.st.dc_to_wc(pgpl_core::geom::Pt::new(
                (r.x0 + r.x1) * 0.5,
                (r.y0 + r.y1) * 0.5,
            ));
            self.ptxt(
                2.0 * xc - center.0,
                2.0 * yc - center.1,
                angle as f32,
                0.5,
                label,
            );
        }
    }

    /// `PGCONF`：填充数组值落在 `[c1, c2)` 内的区域。
    #[allow(clippy::too_many_arguments)]
    pub fn conf(
        &mut self,
        a: &[f32],
        idim: i32,
        jdim: i32,
        i1: i32,
        i2: i32,
        j1: i32,
        j2: i32,
        c1: f32,
        c2: f32,
        tr: &[f64; 6],
    ) -> bool {
        if !check_grid(a.len(), idim, jdim, i1, i2, j1, j2, true) {
            return false;
        }
        if c1 >= c2 {
            return true;
        }
        self.buffer_on();
        let saved = self.st.attrs.fas;
        // 原版 PGPOLY 用当时的 PGFAS；填充语义要求实心
        self.st.attrs.fas = 1;
        for j in (j1 + 1)..=(j2) {
            for i in (i1 + 1)..=(i2) {
                let d = [
                    cav(a, idim as usize, i - 1, j),
                    cav(a, idim as usize, i - 1, j - 1),
                    cav(a, idim as usize, i, j - 1),
                    cav(a, idim as usize, i, j),
                ];
                let mut pts: Vec<(f64, f64)> = Vec::with_capacity(8);
                let (lo, hi) = (c1 as f64, c2 as f64);
                for k in 0..4 {
                    if d[k] >= lo && d[k] < hi {
                        // 角点本身入列：XX = I+IDELT(k+1), YY = J+IDELT(k)
                        pts.push((i as f64 + IDELT[k + 1] as f64, j as f64 + IDELT[k] as f64));
                    }
                    let r = d[(k + 1) % 4] - d[k];
                    if r == 0.0 {
                        continue;
                    }
                    // 原版按上升/下降方向颠倒 C1/C2，以保证环的顶点次序
                    let order = if r > 0.0 { [lo, hi] } else { [hi, lo] };
                    for lev in order {
                        let delta = (lev - d[k]) / r;
                        if delta > 0.0 && delta < 1.0 {
                            pts.push(edge_point(i, j, k, delta));
                        }
                    }
                }
                if pts.len() >= 3 {
                    let wc: Vec<(f64, f64)> = pts.iter().map(|p| gtr(tr, p.0, p.1)).collect();
                    let xs: Vec<f64> = wc.iter().map(|p| p.0).collect();
                    let ys: Vec<f64> = wc.iter().map(|p| p.1).collect();
                    self.poly(&xs, &ys, false);
                }
            }
        }
        self.st.attrs.fas = saved;
        self.buffer_off();
        true
    }

    /// `PGVECT`：画矢量场。
    ///
    /// `c == 0` 时自动取标度，使最长矢量约为网格短边的一半；
    /// `nc < 0` 矢量以终点为锚、`nc > 0` 以起点为锚、`nc == 0` 居中。
    #[allow(clippy::too_many_arguments)]
    pub fn vect(
        &mut self,
        a: &[f32],
        b: &[f32],
        idim: i32,
        jdim: i32,
        i1: i32,
        i2: i32,
        j1: i32,
        j2: i32,
        c: f32,
        nc: i32,
        tr: &[f64; 6],
        blank: f32,
    ) -> bool {
        if !check_grid(a.len(), idim, jdim, i1, i2, j1, j2, true) || b.len() < a.len() {
            return false;
        }
        let idim = idim as usize;
        let mut cc = c as f64;
        if cc == 0.0 {
            let mut mx = 0.0f64;
            for j in j1..=j2 {
                for i in i1..=i2 {
                    let x = cav(a, idim, i, j);
                    let y = cav(b, idim, i, j);
                    if x != blank as f64 && y != blank as f64 {
                        mx = mx.max((x * x + y * y).sqrt());
                    }
                }
            }
            if mx == 0.0 {
                return true;
            }
            let sx = (tr[1] * tr[1] + tr[2] * tr[2]).sqrt();
            let sy = (tr[4] * tr[4] + tr[5] * tr[5]).sqrt();
            cc = sx.min(sy) / mx;
        }
        self.buffer_on();
        for j in j1..=j2 {
            for i in i1..=i2 {
                let ax = cav(a, idim, i, j);
                let ay = cav(b, idim, i, j);
                if ax == blank as f64 && ay == blank as f64 {
                    continue;
                }
                let (gx, gy) = gtr(tr, i as f64, j as f64);
                let (x1, y1, x2, y2) = if nc < 0 {
                    (gx - ax * cc, gy - ay * cc, gx, gy)
                } else if nc == 0 {
                    (
                        gx - 0.5 * ax * cc,
                        gy - 0.5 * ay * cc,
                        gx + 0.5 * ax * cc,
                        gy + 0.5 * ay * cc,
                    )
                } else {
                    (gx, gy, gx + ax * cc, gy + ay * cc)
                };
                self.arro(x1, y1, x2, y2);
            }
        }
        self.buffer_off();
        true
    }

    /// `PGIMAG`：彩色图像。
    ///
    /// 数值 `a1..a2` 按 [`PGSITF`] 传递函数线性/对数/平方根映射到
    /// `PGSCIR` 给定的颜色索引范围。含旋转或切变的 `tr` 只能取其
    /// 外接矩形（图元层以轴对齐矩形贴放位图）。
    ///
    /// [`PGSITF`]: PlotDevice::sitf
    #[allow(clippy::too_many_arguments)]
    pub fn imag(
        &mut self,
        a: &[f32],
        idim: i32,
        jdim: i32,
        i1: i32,
        i2: i32,
        j1: i32,
        j2: i32,
        a1: f32,
        a2: f32,
        tr: &[f64; 6],
    ) -> bool {
        if !check_grid(a.len(), idim, jdim, i1, i2, j1, j2, false) {
            self.warn("PGIMAG: invalid range I1:I2, J1:J2");
            return false;
        }
        if a1 == a2 {
            self.warn("PGIMAG: foreground level = background level");
            return false;
        }
        let (lo, hi) = self.qcir();
        if lo > hi {
            self.warn("PGIMAG: not enough colors available");
            return false;
        }
        self.image_from_grid(a, idim as usize, i1, i2, j1, j2, a1, a2, tr, None, false)
    }

    /// `PGGRAY`：灰度图像。
    ///
    /// 在颜色索引 0（背景）与 1（前景）之间造一条临时渐变并据此着色，
    /// 完成后不改动设备色表——原版靠 `PGSAVE`/`PGUNSA` 达到同样效果。
    /// 可用索引数 > 15 时走原版的 `GRIMG0`（逐像素方块）分支；否则
    /// 原版改用 `GRIMG3` 随机抖动，此处以插值放大近似（不做抖动）。
    #[allow(clippy::too_many_arguments)]
    pub fn gray(
        &mut self,
        a: &[f32],
        idim: i32,
        jdim: i32,
        i1: i32,
        i2: i32,
        j1: i32,
        j2: i32,
        fg: f32,
        bg: f32,
        tr: &[f64; 6],
    ) -> bool {
        if !check_grid(a.len(), idim, jdim, i1, i2, j1, j2, false) {
            self.warn("PGGRAY: invalid range I1:I2, J1:J2");
            return false;
        }
        if fg == bg {
            self.warn("PGGRAY: foreground level = background level");
            return false;
        }
        let (lo, hi) = self.qcir();
        let mut map = self.colors.clone();
        // GRGRAY：索引 lo 取颜色 1（前景），索引 hi 取颜色 0（背景）
        if hi > lo {
            let (r0, g0, b0) = self.colors.get(0).frac();
            let (r1, g1, b1) = self.colors.get(1).frac();
            for i in lo..=hi {
                let t0 = (i - lo) as f32 / (hi - lo) as f32;
                let t1 = 1.0 - t0;
                map.set(i, t0 * r0 + t1 * r1, t0 * g0 + t1 * g1, t0 * b0 + t1 * b1);
            }
        }
        let saved = self.qci();
        self.sci(1);
        let ok = self.image_from_grid(
            a,
            idim as usize,
            i1,
            i2,
            j1,
            j2,
            fg,
            bg,
            tr,
            Some(map),
            hi - lo <= 15,
        );
        self.sci(saved);
        ok
    }

    /// `PGIMAG`/`PGGRAY` 的公共部分：量化为索引图并贴放。
    #[allow(clippy::too_many_arguments)]
    fn image_from_grid(
        &mut self,
        a: &[f32],
        idim: usize,
        i1: i32,
        i2: i32,
        j1: i32,
        j2: i32,
        a1: f32,
        a2: f32,
        tr: &[f64; 6],
        map: Option<ColorMap>,
        smooth: bool,
    ) -> bool {
        let (nxp, nyp) = ((i2 - i1 + 1) as usize, (j2 - j1 + 1) as usize);
        let mut data = vec![0u8; nxp * nyp];
        let span = (a2 - a1) as f64;
        for (row, j) in (j1..=j2).rev().enumerate() {
            for (col, i) in (i1..=i2).enumerate() {
                let mut v = cav(a, idim, i, j);
                // 越界截断到 [a1, a2]
                if a2 > a1 {
                    v = v.min(a2 as f64).max(a1 as f64);
                } else {
                    v = v.min(a1 as f64).max(a2 as f64);
                }
                let t = ((v - a1 as f64) / span) as f32;
                data[row * nxp + col] = self.transfer_index(t).clamp(0, 255) as u8;
            }
        }
        let img = match Image::from_data(nxp, nyp, data) {
            Some(i) => Arc::new(i),
            None => return false,
        };
        // 目标矩形：变换 (I1-0.5, J1-0.5) .. (I2+0.5, J2+0.5) 的四角
        let corners = [
            (i1 as f64 - 0.5, j1 as f64 - 0.5),
            (i2 as f64 + 0.5, j1 as f64 - 0.5),
            (i1 as f64 - 0.5, j2 as f64 + 0.5),
            (i2 as f64 + 0.5, j2 as f64 + 0.5),
        ];
        let mut x0 = f64::MAX;
        let mut x1 = f64::MIN;
        let mut y0 = f64::MAX;
        let mut y1 = f64::MIN;
        for (gx, gy) in corners {
            let w = gtr(tr, gx, gy);
            let p = self.st.wc_to_px(w.0, w.1);
            x0 = x0.min(p.x as f64);
            x1 = x1.max(p.x as f64);
            y0 = y0.min(p.y as f64);
            y1 = y1.max(p.y as f64);
        }
        if tr[2] != 0.0 || tr[4] != 0.0 {
            self.warn("image rotated/sheared: axis-aligned bounding box used");
        }
        let cmap = Arc::new(map.unwrap_or_else(|| self.colors.clone()));
        self.flush_line();
        self.emit_clip();
        self.list.push(crate::driver::Prim::Image {
            dst: Rect::new(x0 as f32, y0 as f32, x1 as f32, y1 as f32),
            img,
            cmap,
            smooth,
        });
        self.dirty = true;
        true
    }

    /// `PGWEDG`：在面板一侧画灰度/彩色色标条。
    ///
    /// `side` 首字符 `B`/`T`/`L`/`R` 决定方位，第二个字符 `I`=图像、
    /// `G`=灰度（缺省按灰度）；`width`、`disp` 以字符高度为单位。
    pub fn wedg(
        &mut self,
        fg: f32,
        bg: f32,
        side: &str,
        width: f32,
        disp: f32,
        label: &str,
    ) -> bool {
        let mut chars = side.trim().chars();
        let (nside, horiz) = match chars.next().map(|c| c.to_ascii_uppercase()) {
            Some('B') => (1, true),
            Some('T') => (2, true),
            Some('L') => (3, false),
            Some('R') => (4, false),
            _ => {
                self.warn("Invalid \"SIDE\" argument in PGWEDG.");
                return false;
            }
        };
        let mut image = false;
        match chars.next() {
            None => {}
            Some('I') | Some('i') => image = true,
            Some('G') | Some('g') => {}
            // 原版此处只告警不返回（且未给 IMAGE 赋值，属于原库 bug）；
            // 这里保留告警但继续作图，并把缺省定为 PGGRAY
            _ => self.warn("Invalid \"SIDE\" argument in PGWEDG."),
        }
        let (wxa, wxb, wya, wyb) = self.qwin();
        let (xa, xb, ya, yb) = self.qvp();
        let oldch = self.qch();
        // 单位字符高度（NDC）
        self.sch(1.0);
        let (xch, ych) = self.qcs(0);
        let ndcsiz = if horiz { ych as f64 } else { xch as f64 };
        let vwidth = width as f64 * ndcsiz * oldch as f64;
        let vdisp = disp as f64 * ndcsiz * oldch as f64;
        // 标注文字占用的宽度（字符高度数）
        let labwid = if label.trim().is_empty() { 2.2 } else { 3.2 };
        let newch = (0.6 * vwidth / (labwid * ndcsiz)) as f32;
        self.sch(newch);
        let wedwid = vwidth * (1.0 - 0.6);
        let (mut vxa, mut vxb, mut vya, mut vyb) = (xa, xb, ya, yb);
        match nside {
            1 => {
                vyb = ya - vdisp;
                vya = vyb - wedwid;
            }
            2 => {
                vya = yb + vdisp;
                vyb = vya + wedwid;
            }
            3 => {
                vxb = xa - vdisp;
                vxa = vxb - wedwid;
            }
            _ => {
                vxa = xb + vdisp;
                vxb = vxa + wedwid;
            }
        }
        self.buffer_on();
        self.svp(vxa as f32, vxb as f32, vya as f32, vyb as f32);
        let (f1, b1) = (fg.max(bg), fg.min(bg));
        // 100 个单元的楔形数组
        let n = 100i32;
        let inc = (f1 - b1) / (n - 1) as f32;
        let arr: Vec<f32> = (0..n).map(|k| b1 + k as f32 * inc).collect();
        let tr: [f64; 6] = [0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        if horiz {
            self.swin(1.0, n as f64, 0.9, 1.1);
            if image {
                self.imag(&arr, n, 1, 1, n, 1, 1, fg, bg, &tr);
            } else {
                self.gray(&arr, n, 1, 1, n, 1, 1, fg, bg, &tr);
            }
            self.swin(b1 as f64, f1 as f64, 0.0, 1.0);
        } else {
            self.swin(0.9, 1.1, 1.0, n as f64);
            if image {
                self.imag(&arr, 1, n, 1, 1, 1, n, fg, bg, &tr);
            } else {
                self.gray(&arr, 1, n, 1, 1, 1, n, fg, bg, &tr);
            }
            self.swin(0.0, 1.0, b1 as f64, f1 as f64);
        }
        // 带刻度的边框：轴的外侧朝向标注
        match nside {
            1 => {
                self.box_("BCNST", 0.0, 0, "BC", 0.0, 0);
            }
            2 => {
                self.box_("BCMST", 0.0, 0, "BC", 0.0, 0);
            }
            3 => {
                self.box_("BC", 0.0, 0, "BCNST", 0.0, 0);
            }
            _ => {
                self.box_("BC", 0.0, 0, "BCMST", 0.0, 0);
            }
        }
        if !label.trim().is_empty() {
            self.mtxt(side.trim(), 2.2, 1.0, 1.0, label.trim());
        }
        self.svp(xa as f32, xb as f32, ya as f32, yb as f32);
        self.swin(wxa, wxb, wya, wyb);
        self.sch(oldch);
        self.buffer_off();
        true
    }

    /// `PGHI2D`：把二维数组画成一叠断面直方图。
    ///
    /// `x` 给出各列的网格坐标（长度 `ix2-ix1+1`），`center` 指明它是
    /// 柱心还是柱左边缘；`bias` 为相邻断面的纵向抬升量，`ioff` 为
    /// 横向错位量（产生倾斜效果）。`iy1 > iy2` 时按逆序画断面。
    ///
    /// 原版不校验 `NYV`，此处额外用它拦截越界读取。原版的 `YLIMS`
    /// 是输出用工作数组（保存最后的遮挡限值），此处作为内部状态处理。
    #[allow(clippy::too_many_arguments)]
    pub fn hi2d(
        &mut self,
        data: &[f32],
        ndim: i32,
        jdim: i32,
        ix1: i32,
        ix2: i32,
        iy1: i32,
        iy2: i32,
        x: &[f64],
        ioff: i32,
        bias: f64,
        center: bool,
    ) -> bool {
        if ix1 > ix2 {
            return false;
        }
        let nelmx = (ix2 - ix1 + 1) as usize;
        if !check_grid(
            data.len(),
            ndim,
            jdim,
            ix1,
            ix2,
            iy1.min(iy2),
            iy1.max(iy2),
            false,
        ) || x.len() < nelmx
        {
            self.warn("PGHI2D: invalid range or array");
            return false;
        }
        let yblc = self.st.win.yblc as f64;
        let mut ylims = vec![yblc; nelmx];
        self.buffer_on();
        let inc = if iy1 > iy2 { -1 } else { 1 };
        let mut noff = 0i32;
        let mut cbias = 0.0f64;
        let mut iy = iy1;
        loop {
            let mut ynwas = cbias;
            let mut ylimws = cbias;
            let mut xnwas = his1(x, nelmx, center, 1 + noff);
            let mut pendow = false;
            let mut first = true;
            let mut ylim = yblc;
            for ix in ix1..=ix2 {
                // 原版的 IXPT 总是等于 IX - IX1 + 1，直接用偏移量
                let ipt = (ix - ix1) as usize;
                let yn = data[(iy as usize - 1) * ndim as usize + (ix as usize - 1)] as f64 + cbias;
                let xn = his1(x, nelmx, center, ix - ix1 + noff + 2);
                ylim = ylims[ipt];
                let (hplot, vplot, vto, vfrom);
                if yn > ylim {
                    ylims[ipt] = yn;
                    hplot = true;
                    vplot = true;
                    vto = yn;
                    vfrom = if ynwas > ylimws { ynwas } else { ylim };
                } else {
                    hplot = false;
                    if ynwas > ylimws {
                        vplot = true;
                        vfrom = ynwas;
                        vto = ylim;
                    } else {
                        vplot = false;
                        vfrom = 0.0;
                        vto = 0.0;
                    }
                }
                if vplot {
                    if !pendow {
                        if first {
                            self.move_to(xnwas, vto.max(cbias), false);
                            first = false;
                        } else {
                            self.move_to(xnwas, vfrom, false);
                        }
                    }
                    self.draw_to(xnwas, vto, false);
                    if hplot {
                        self.draw_to(xn, yn, false);
                    }
                }
                pendow = hplot;
                ylimws = ylim;
                ynwas = yn;
                xnwas = xn;
            }
            if pendow {
                // 收尾：从最后一个柱的右边缘落到窗口底（或本断面的基线）
                self.draw_to(xnwas, ylim.max(cbias), false);
            }
            // 若设定了横向错位，把限值数组同步平移
            if ioff > 0 {
                // 向低索引平移：前段后移，空出的尾部置基线
                let s = (ioff as usize).min(nelmx);
                ylims.copy_within(s.., 0);
                ylims[nelmx - s..].fill(yblc);
            } else if ioff < 0 {
                let s = ((-ioff) as usize).min(nelmx);
                ylims.copy_within(..nelmx - s, s);
                ylims[..s].fill(yblc);
            }
            cbias += bias;
            noff += ioff;
            if iy == iy2 {
                break;
            }
            iy += inc;
        }
        self.buffer_off();
        true
    }
}

/// `PGHIS1`：把柱序号换算为 x 坐标，越界时按等间距外推。
fn his1(x: &[f64], nelmx: usize, center: bool, ixv: i32) -> f64 {
    let n = nelmx as i32;
    let g = |k: i32| x[(k - 1) as usize];
    // 原版假设 NELMX >= 2（需要相邻柱外推）；单柱时退化为柱心坐标
    if x.is_empty() {
        return 0.0;
    }
    if nelmx < 2 || x.len() < 2 {
        return g(1);
    }
    if center {
        if ixv > 1 && ixv <= n {
            (g(ixv - 1) + g(ixv)) * 0.5
        } else if ixv <= 1 {
            g(1) - 0.5 * (g(2) - g(1)) * (3 - 2 * ixv) as f64
        } else {
            g(n) + 0.5 * (g(n) - g(n - 1)) * ((ixv - n) * 2 - 1) as f64
        }
    } else if ixv >= 1 && ixv <= n {
        g(ixv)
    } else if ixv < 1 {
        g(1) - (g(2) - g(1)) * (1 - ixv) as f64
    } else {
        g(n) + (g(n) - g(n - 1)) * (ixv - n) as f64
    }
}

// 由「首值 + 增量」生成 `n` 个等值线水平。
///
/// PGPLOT 的 `PGCONT`/`PGCONS` 只接受显式列表，本函数为 Rust 侧
/// 提供常见的「首值 + 增量」写法，等价于 `PGCONT` 前先填好 `C()`。
pub fn levels_auto(first: f32, incr: f32, n: usize) -> Vec<f32> {
    (0..n).map(|k| first + k as f32 * incr).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{Caps, Prim, RenderCtx};
    use pgpl_core::geom::Pt;

    #[derive(Default)]
    struct Rec {
        prims: Vec<Prim>,
        /// PGENV 画框产生的基准图元数，便于只考察本次调用的新增部分
        base: usize,
    }

    impl Driver for Rec {
        fn name(&self) -> &str {
            "REC"
        }
        fn caps(&self) -> Caps {
            Caps {
                color: true,
                max_ci: 32,
                ..Caps::default()
            }
        }
        fn page_size(&self) -> (u32, u32) {
            (800, 600)
        }
        fn dpi(&self) -> (f32, f32) {
            (100.0, 100.0)
        }
        fn submit(&mut self, p: &[Prim], _c: &RenderCtx<'_>) {
            self.prims.extend_from_slice(p);
        }
    }

    fn dev() -> PlotDevice<Rec> {
        let mut d = PlotDevice::new(Rec::default());
        d.open().unwrap();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        d.update().unwrap();
        let base = d.drv.prims.len();
        d.drv.base = base;
        d
    }

    /// 提交并取回 `dev()` 之后产生的所有图元（可重复调用，结果一致）。
    fn new_prims(d: &mut PlotDevice<Rec>) -> Vec<Prim> {
        d.update().unwrap();
        d.drv.prims[d.drv.base..].to_vec()
    }

    fn strokes(d: &mut PlotDevice<Rec>) -> Vec<Vec<Pt>> {
        new_prims(d)
            .iter()
            .filter_map(|p| match p {
                Prim::Stroke { pts, .. } => Some(pts.clone()),
                _ => None,
            })
            .collect()
    }

    fn fills(d: &mut PlotDevice<Rec>) -> usize {
        new_prims(d)
            .iter()
            .filter(|p| matches!(p, Prim::Fill { .. }))
            .count()
    }

    fn images(d: &mut PlotDevice<Rec>) -> Vec<(Rect, Vec<u8>, usize, usize, bool)> {
        new_prims(d)
            .iter()
            .filter_map(|p| match p {
                Prim::Image {
                    dst, img, smooth, ..
                } => Some((*dst, img.data.clone(), img.w, img.h, *smooth)),
                _ => None,
            })
            .collect()
    }

    /// 以 `f(i, j)` 构造列主序数组（1-based）。
    fn grid(idim: i32, jdim: i32, f: impl Fn(i32, i32) -> f32) -> Vec<f32> {
        let mut v = vec![0.0f32; (idim * jdim) as usize];
        for j in 1..=jdim {
            for i in 1..=idim {
                v[(j as usize - 1) * idim as usize + i as usize - 1] = f(i, j);
            }
        }
        v
    }

    const ID: [f64; 6] = [0.0, 1.0, 0.0, 0.0, 1.0, 0.0];

    /// 列主序下标（`i`/`j` 为 1-based），与 [`cav`] 一致。
    fn ix(idim: i32, i: i32, j: i32) -> usize {
        ((j - 1) * idim + (i - 1)) as usize
    }

    #[test]
    fn rnge_leaves_margin_and_hugs_zero() {
        assert_eq!(rnge(1.0, 2.0), (0.9, 2.1));
        // 不跨越 0 时不会钳位
        assert_eq!(rnge(-2.0, -1.0), (-2.1, -0.9));
        // 贴零时钳到零，不把 0 挤出轴外
        assert_eq!(rnge(0.0, 1.0), (0.0, 1.1));
        assert_eq!(rnge(-1.0, 0.0), (-1.1, 0.0));
    }

    #[test]
    fn levels_auto_builds_arithmetic_sequence() {
        assert_eq!(levels_auto(2.0, 1.5, 4), vec![2.0, 3.5, 5.0, 6.5]);
        assert!(levels_auto(1.0, 1.0, 0).is_empty());
    }

    #[test]
    fn cell_segments_crosses_one_edge_pair_per_cell() {
        // A(I, J) = I：等值线 2.5 只在 i=3 的列上穿过，与 j 无关
        let a = grid(4, 3, |i, _| i as f32);
        let seg = cell_segments(&a, 4, 1, 4, 1, 3, &[2.5], None);
        assert_eq!(seg.len(), 2, "j=2..=3 各一段");
        // 底边（y = j-1）与右边（x = i）上的两个交点
        let pts: Vec<(f64, f64)> = vec![seg[0].0, seg[0].1];
        assert!(pts.iter().all(|p| (p.0 - 2.5).abs() < 1e-9), " {:?}", pts);
    }

    #[test]
    fn cell_segments_resolves_saddle_by_neighbourhood() {
        // 3×3 棋盘：4 个单元格（i,j = 2..=3）角点全部跨线，
        // 每个都是鞍点 → 各出 2 段
        let a = grid(3, 3, |i, j| if (i + j) % 2 == 0 { 1.0 } else { 0.0 });
        let seg = cell_segments(&a, 3, 1, 3, 1, 3, &[0.5], None);
        assert_eq!(seg.len(), 8, "{:?}", seg);
        // 表决靠「低于电平的邻点多于半数」，因此整体亮暗翻转不应改变配对
        let b = grid(3, 3, |i, j| if (i + j) % 2 == 0 { 0.0 } else { 1.0 });
        let mut s1: Vec<_> = seg.iter().flat_map(|(p, q)| [*p, *q]).collect();
        let mut s2: Vec<_> = cell_segments(&b, 3, 1, 3, 1, 3, &[0.5], None)
            .iter()
            .flat_map(|(p, q)| [*p, *q])
            .collect();
        let key = |p: &(f64, f64)| (p.0 / 0.5).round() as i32 * 1000 + (p.1 / 0.5).round() as i32;
        s1.sort_by_key(|&p| key(&p));
        s2.sort_by_key(|&p| key(&p));
        assert_eq!(s1, s2, "亮暗翻转后交点位置应一致");
    }

    #[test]
    fn cons_emits_one_polyline_per_segment() {
        let mut d = dev();
        let a = grid(4, 3, |i, _| i as f32);
        assert!(d.cons(&a, 4, 3, 1, 4, 1, 3, &[2.5], 1, &ID));
        let s = strokes(&mut d);
        assert_eq!(s.len(), 2);
        assert!(s.iter().all(|p| p.len() == 2));
        // NC 符号在 PGCONS 中无意义
        let mut e = dev();
        assert!(e.cons(&a, 4, 3, 1, 4, 1, 3, &[2.5], -1, &ID));
        assert_eq!(strokes(&mut e).len(), 2);
        // NC=0 什么也不画
        let mut f = dev();
        assert!(f.cons(&a, 4, 3, 1, 4, 1, 3, &[2.5], 0, &ID));
        assert!(new_prims(&mut f).is_empty());
    }

    #[test]
    fn cons_rejects_bad_range_and_short_list() {
        let mut d = dev();
        let a = grid(4, 3, |i, j| (i + j) as f32);
        // I1 >= I2
        assert!(!d.cons(&a, 4, 3, 2, 2, 1, 3, &[2.5], 1, &ID));
        // 数组不够长
        assert!(!d.cons(&a, 4, 3, 1, 4, 1, 3, &[2.5], 4, &ID));
    }

    #[test]
    fn conb_skips_cells_touching_blank() {
        let a = grid(4, 3, |i, _| i as f32);
        let full = cell_segments(&a, 4, 1, 4, 1, 3, &[2.5], None);
        assert_eq!(full.len(), 2);
        // 只把属于第二行单元格的一个角点置空白：仅该单元被跳过
        let mut b = a.clone();
        b[ix(4, 2, 1)] = -99.0; // A(2,1)
        let cut = cell_segments(&b, 4, 1, 4, 1, 3, &[2.5], Some(-99.0));
        assert_eq!(cut.len(), 1, "{:?}", cut);
        // 不用 blank 时，-99 只是换了穿过的两条边（仍出 2 段），
        // 这正是 PGCONB 需要单独存在的原因
        assert_eq!(cell_segments(&b, 4, 1, 4, 1, 3, &[2.5], None).len(), 2);
    }

    #[test]
    fn trace_panel_closes_contour_around_a_bump() {
        // 中心高、四周低的尖峰，等值线 5.0 应围成一个闭合环
        let a = grid(9, 9, |i, j| {
            10.0 - ((i - 5) * (i - 5) + (j - 5) * (j - 5)) as f32
        });
        let lines = trace_panel(&a, 9, 1, 9, 1, 9, 5.0);
        assert_eq!(lines.len(), 1, " {:?}", lines.len());
        let l = &lines[0];
        assert!(l.len() > 8, "闭合环应有足够多段: {}", l.len());
        assert_eq!(l.first().unwrap(), l.last().unwrap(), "闭合环首尾重合");
    }

    #[test]
    fn cont_picks_style_by_sign_and_restores_ls() {
        let a = grid(9, 9, |i, j| {
            10.0 - ((i - 5) * (i - 5) + (j - 5) * (j - 5)) as f32
        });
        let mut d = dev();
        d.sls(3);
        // 同一个数据面上 +5 与 -5 两条等值线都存在
        assert!(d.cont(&a, 9, 9, 1, 9, 1, 9, &[5.0, -5.0], 2, &ID));
        let codes: Vec<_> = new_prims(&mut d)
            .iter()
            .filter_map(|p| match p {
                Prim::Stroke { style, .. } => Some(style.code()),
                _ => None,
            })
            .collect();
        assert!(!codes.is_empty());
        // NC > 0：正值用线型 1，负值用线型 2
        assert!(codes.contains(&1), "未见到正值等值线");
        assert!(codes.contains(&2), "未见到负值等值线");
        assert!(!codes.contains(&3), "不应沿用调用前的线型");
        // PGCONX 结束时恢复调用前的线型
        assert_eq!(d.qls(), 3);

        // NC < 0：一律沿用当前线型（这里全为码 3 的点划线）
        let mut e = dev();
        e.sls(3);
        assert!(e.cont(&a, 9, 9, 1, 9, 1, 9, &[5.0, -5.0], -2, &ID));
        let st = new_prims(&mut e)
            .iter()
            .filter(|p| matches!(p, Prim::Stroke { .. }))
            .count();
        assert!(st > 0);
        assert!(new_prims(&mut e).iter().all(|p| match p {
            Prim::Stroke { style, .. } => style.code() == 3,
            _ => true,
        }));
    }

    #[test]
    fn conl_places_labels_only_after_minint_segments() {
        let a = grid(21, 21, |i, j| {
            10.0 - ((i - 11) * (i - 11) + (j - 11) * (j - 11)) as f32 / 4.0
        });
        // 间隔大于环长：不打标签
        let mut d = dev();
        let n0 = new_prims(&mut d).len();
        assert!(d.conl(&a, 21, 21, 1, 21, 1, 21, 6.0, &ID, "6", 1000, 500));
        assert_eq!(new_prims(&mut d).len(), n0);
        // 合理间隔：至少一个标签（文本以描边图元体现）
        let mut e = dev();
        let m0 = new_prims(&mut e).len();
        assert!(e.conl(&a, 21, 21, 1, 21, 1, 21, 6.0, &ID, "6", 5, 2));
        assert!(new_prims(&mut e).len() > m0);
        // 空标签直接返回假
        assert!(!e.conl(&a, 21, 21, 1, 21, 1, 21, 6.0, &ID, "  ", 5, 2));
    }

    #[test]
    fn conf_early_returns_and_fills_in_range() {
        let a = grid(5, 5, |i, j| (i + j) as f32);
        let mut d = dev();
        // C1 >= C2：合法但什也不画
        assert!(d.conf(&a, 5, 5, 1, 5, 1, 5, 4.0, 3.0, &ID));
        assert!(new_prims(&mut d).is_empty());
        // 正常区间：每个命中单元格一个多边形
        let mut e = dev();
        let fas = e.qfs();
        assert!(e.conf(&a, 5, 5, 1, 5, 1, 5, 3.0, 5.0, &ID));
        assert!(fills(&mut e) > 0, "应有填充多边形");
        // 不改变用户设定的 PGFAS
        assert_eq!(e.qfs(), fas);
    }

    #[test]
    fn vect_autoscales_and_skips_blank() {
        let a = grid(4, 3, |_, _| 1.0);
        let b = grid(4, 3, |_, _| 0.0);
        let mut d = dev();
        assert!(d.vect(&a, &b, 4, 3, 1, 4, 1, 3, 2.0, 0, &ID, -1e9));
        let n = strokes(&mut d).len();
        assert_eq!(n, 12, "4x3 网格每个点一个箭头");
        // 把中心点的 A/B 同时置白：该点不画
        let mut a2 = a.clone();
        let mut b2 = b.clone();
        a2[ix(4, 2, 2)] = -1e9;
        b2[ix(4, 2, 2)] = -1e9;
        let mut e = dev();
        assert!(e.vect(&a2, &b2, 4, 3, 1, 4, 1, 3, 2.0, 0, &ID, -1e9));
        assert_eq!(strokes(&mut e).len(), n - 1);
        // C=0 自动标度；全零矢量时直接返回且不画图
        let z = grid(4, 3, |_, _| 0.0);
        let mut f = dev();
        assert!(f.vect(&z, &z, 4, 3, 1, 4, 1, 3, 0.0, 0, &ID, -1e9));
        assert!(new_prims(&mut f).is_empty());
        let mut g = dev();
        assert!(g.vect(&a, &b, 4, 3, 1, 4, 1, 3, 0.0, 0, &ID, -1e9));
        assert_eq!(strokes(&mut g).len(), n);
    }

    #[test]
    fn vect_anchor_modes_change_geometry_not_count() {
        let a = grid(4, 3, |i, j| (i - j) as f32);
        let b = grid(4, 3, |i, j| (i + j) as f32);
        let mut prev = Vec::new();
        for nc in [-1, 0, 1] {
            let mut d = dev();
            assert!(d.vect(&a, &b, 4, 3, 1, 4, 1, 3, 1.0, nc, &ID, -1e9));
            let s = strokes(&mut d);
            if !prev.is_empty() {
                // 锚点不同，几何必不同
                assert_ne!(s, prev, "nc={} 应产生不同箭杆", nc);
            }
            assert_eq!(s.len(), 12);
            prev = s;
        }
    }

    #[test]
    fn imag_emits_index_image_through_transfer_function() {
        // 列为主：A(1,*)=0，A(2,*)=1
        let a = vec![0.0f32, 1.0, 0.0, 1.0];
        let mut d = dev();
        assert!(d.imag(&a, 2, 2, 1, 2, 1, 2, 0.0, 1.0, &ID));
        let im = images(&mut d);
        assert_eq!(im.len(), 1);
        let (dst, data, w, h, smooth) = im[0].clone();
        assert_eq!((w, h), (2, 2));
        assert!(!smooth, "PGIMAG 走 GRIMG0，不插值");
        // CI 范围默认 1..32，线性传递
        assert_eq!(data, vec![1u8, 32, 1, 32]);
        // 目标矩形对应网格 (0.5,0.5)..(2.5,2.5) 的变换结果
        let p0 = d.st.wc_to_px(0.5, 0.5);
        let p1 = d.st.wc_to_px(2.5, 2.5);
        assert!((f64::from(dst.x0) - f64::from(p0.x.min(p1.x))).abs() < 0.51);
        assert!((f64::from(dst.y0) - f64::from(p0.y.min(p1.y))).abs() < 0.51);
    }

    #[test]
    fn imag_honours_sitf_and_scir() {
        let a = vec![0.0f32, 1.0, 0.0, 1.0];
        let mut d = dev();
        assert!(d.scir(1, 16));
        assert!(d.sitf(2));
        assert!(d.imag(&a, 2, 2, 1, 2, 1, 2, 0.0, 1.0, &ID));
        let (_, data, _, _, _) = images(&mut d)[0].clone();
        assert_eq!(data, vec![1, 16, 1, 16]);
        // 中间值在平方根传递下偏向上限
        let mut e = dev();
        assert!(e.scir(1, 32));
        e.sitf(0);
        let m = vec![0.5f32, 0.5, 0.5, 0.5];
        assert!(e.imag(&m, 2, 2, 1, 2, 1, 2, 0.0, 1.0, &ID));
        let (_, data, ..) = images(&mut e)[0].clone();
        assert!(data.iter().all(|v| *v == 17), "线性中点 = 17: {:?}", data);
    }

    #[test]
    fn imag_rejects_degenerate_input() {
        let a = vec![0.0f32, 1.0, 0.0, 1.0];
        let mut d = dev();
        // 前/后景电平相同
        assert!(!d.imag(&a, 2, 2, 1, 2, 1, 2, 1.0, 1.0, &ID));
        // 索引越界
        assert!(!d.imag(&a, 2, 2, 1, 3, 1, 2, 0.0, 1.0, &ID));
    }

    #[test]
    fn gray_leaves_device_color_table_untouched() {
        let a = vec![0.0f32, 1.0, 0.0, 1.0];
        let mut d = dev();
        let before: Vec<_> = (0..=32).map(|i| d.colors.get(i)).collect();
        let ci = d.qci();
        assert!(d.gray(&a, 2, 2, 1, 2, 1, 2, 1.0, 0.0, &ID));
        let after: Vec<_> = (0..=32).map(|i| d.colors.get(i)).collect();
        assert_eq!(before, after, "PGGRAY 不应改写设备色表");
        assert_eq!(d.qci(), ci, "临时 PGSCI(1) 应被还原");
        let im = images(&mut d);
        assert_eq!(im.len(), 1);
        // GRGRAY：A1=FG → 索引 lo，A2=BG → 索引 hi；行 0 对应 j=j2（图行自上而下）
        let ramp = im[0].1.clone();
        assert_eq!(ramp, vec![32, 1, 32, 1]);
        assert!(!im[0].4, "索引数 > 15 时走 GRIMG0（不插值）");
    }

    #[test]
    fn wedg_validates_side_and_restores_viewport() {
        let mut d = dev();
        d.clear_warnings();
        assert!(
            !d.wedg(1.0, 0.0, "X", 4.0, 1.0, "flux"),
            "首字符非法应直接返回"
        );
        // 第二字符非法：原版只告警不中断（PGPLOT 行为）
        assert!(d.wedg(1.0, 0.0, "BX", 4.0, 1.0, ""));
        assert_eq!(
            d.warnings().iter().filter(|w| w.contains("PGWEDG")).count(),
            2,
            " {:?}",
            d.warnings()
        );
        let vp = d.qvp();
        let win = d.qwin();
        let ch = d.qch();
        assert!(d.wedg(1.0, 0.0, "B", 4.0, 1.0, "flux"));
        // 画完必须把视口/窗口/字符高还原
        assert_eq!(d.qvp(), vp);
        assert_eq!(d.qwin(), win);
        assert!((d.qch() - ch).abs() < 1e-6);
        assert!(images(&mut d).is_empty() || !new_prims(&mut d).is_empty());
        // 左右侧为竖直楔形
        let mut e = dev();
        assert!(e.wedg(1.0, 0.0, "R", 4.0, 1.0, ""));
        assert!(!new_prims(&mut e).is_empty());
    }

    #[test]
    fn hi2d_draws_sections_and_validates_input() {
        // 3 列× 4 断面的斜坡数据
        let data = grid(3, 4, |i, j| (i + j) as f32);
        let x: Vec<f64> = (0..3).map(|k| 1.0 + k as f64 * 2.0).collect();
        let mut d = dev();
        assert!(d.hi2d(&data, 3, 4, 1, 3, 1, 4, &x, 0, 0.0, false));
        assert!(!new_prims(&mut d).is_empty());
        // IX2 < IX1 直接拒绝
        let mut e = dev();
        assert!(!e.hi2d(&data, 3, 4, 3, 1, 1, 4, &x, 0, 0.0, false));
        // IY1 > IY2 允许（逆序断面）
        let mut f = dev();
        assert!(f.hi2d(&data, 3, 4, 1, 3, 4, 1, &x, 1, 0.5, true));
        // 列坐标不够长
        let mut g = dev();
        assert!(!g.hi2d(&data, 3, 4, 1, 3, 1, 4, &[1.0, 2.0], 0, 0.0, false));
        // IOFF 大于列数不应崩溃
        let mut h = dev();
        assert!(h.hi2d(&data, 3, 4, 1, 3, 1, 4, &x, 99, 1.0, false));
        let mut i = dev();
        assert!(i.hi2d(&data, 3, 4, 1, 3, 1, 4, &x, -99, 1.0, false));
    }

    #[test]
    fn his1_extrapolates_outside_the_grid() {
        let x = [1.0, 3.0, 5.0];
        // 非柱心：直接取列坐标
        assert_eq!(his1(&x, 3, false, 2), 3.0);
        assert_eq!(his1(&x, 3, false, 0), -1.0);
        assert_eq!(his1(&x, 3, false, 4), 7.0);
        // 柱心：相邻两柱中点
        assert_eq!(his1(&x, 3, true, 2), 2.0);
        assert_eq!(his1(&x, 3, true, 1), 1.0 - 0.5 * 2.0 * 1.0);
        assert_eq!(his1(&x, 3, true, 4), 5.0 + 0.5 * 2.0 * 1.0);
        // 单柱退化为柱坐标，不外推
        assert_eq!(his1(&[2.0], 1, true, 3), 2.0);
    }

    #[test]
    fn rotated_transform_falls_back_to_bounding_box() {
        let a = vec![0.0f32, 1.0, 0.0, 1.0];
        let mut d = dev();
        // TR(3)=0.5：带切变，仅取外接矩形（原版无此限制）
        let tr = [0.0, 1.0, 0.5, 0.0, 1.0, 0.0];
        assert!(d.imag(&a, 2, 2, 1, 2, 1, 2, 0.0, 1.0, &tr));
        let im = images(&mut d);
        assert_eq!(im.len(), 1);
        // 外接矩形比无切变时更宽
        let mut e = dev();
        assert!(e.imag(&a, 2, 2, 1, 2, 1, 2, 0.0, 1.0, &ID));
        assert!(im[0].0.x1 - im[0].0.x0 > images(&mut e)[0].0.x1 - images(&mut e)[0].0.x0);
    }

    #[test]
    fn stroke_wc_ignores_single_point_lines() {
        // 验证辅函数不会因退化输入产生图元
        let mut d = dev();
        let empty: Vec<(f64, f64)> = vec![(1.0, 1.0)];
        stroke_wc(&mut d, &empty);
        stroke_wc(&mut d, &[]);
        d.update().unwrap();
        assert!(new_prims(&mut d).is_empty());
    }
}
