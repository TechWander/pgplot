//! 高层绘图例程：箭头、误差棒、直方图、矩形、圆、散点、标识行等。
//!
//! 对应 `PGARRO`/`PGERR?`/`PGBIN`/`PGHIST`/`PGRECT`/`PGCIRC`/`PGPNTS`/
//! `PGPIXL`/`PGIDEN`/`PGSAVE`/`PGUNSA`/`PGASK` 等。所有例程都只产生
//! 设备像素图元，因此任何后端（光栅、矢量、远程）都能一致复现。

use pgpl_core::geom::{Pt, Rect};
use pgpl_core::image::Image;

use std::sync::Arc;

use crate::device::PlotDevice;
use crate::driver::{Driver, FillStyle};

/// 一次可回放/撤销的属性快照（对应 `PGSAVE` 压栈的内容）。
#[derive(Clone, Copy, Debug)]
pub struct SavedAttrs {
    /// 字体
    pub font: u8,
    /// 字符高度倍数
    pub ch: f32,
    /// 颜色索引
    pub ci: i32,
    /// 填充样式码
    pub fs: i32,
    /// 线型码
    pub ls: i32,
    /// 线宽
    pub lw: i32,
    /// 笔位置（世界坐标，同 `PGQPOS`）
    pub pen: (f64, f64),
    /// 箭头 (AHFS, AHANG, AHBARB)
    pub ah: (i32, f32, f32),
    /// 文本背景色
    pub tbg: i32,
    /// 阴影线参数
    pub hs: (f32, f32, f32),
    /// 裁剪开关
    pub clip: bool,
}

impl<D: Driver> PlotDevice<D> {
    // ------------------------------------------------------------ 误差棒

    /// `PGTIKL`：把末端短线长度 `T`（字符高度倍数）换算成世界坐标增量。
    ///
    /// 严格照抄：`XL = T*PGXSP*0.15/PGXSCL`，`YL = T*PGXSP*0.15/PGYSCL`
    /// （注意 y 也使用 `PGXSP`，这是原版行为）。
    pub fn tickl(&self, t: f64) -> (f64, f64) {
        let xsp = self.st.xsp() as f64;
        let xl = t * xsp * 0.15 / self.st.scale.xscl as f64;
        let yl = t * xsp * 0.15 / self.st.scale.yscl as f64;
        (xl, yl)
    }

    /// `PGERR1`：画单个误差棒。
    ///
    /// `dir`：1=x 正向、2=y 正向、3=x 负向、4=y 负向、
    /// 5=x 双向、6=y 双向；`t` 为末端短线长度（字符高度倍数）。
    pub fn err1(&mut self, dir: i32, x: f64, y: f64, e: f64, t: f64) {
        if !(1..=6).contains(&dir) {
            return;
        }
        let (xtik, ytik) = self.tickl(t);
        self.buffer_on();
        // 起点（双向时先移到负端）
        let (mut xx, mut yy) = match dir {
            5 => (x - e, y),
            6 => (x, y - e),
            _ => (x, y),
        };
        if t != 0.0 {
            match dir {
                5 => self.seg_wc((xx, yy - ytik), (xx, yy + ytik)),
                6 => self.seg_wc((xx - xtik, yy), (xx + xtik, yy)),
                _ => {}
            }
        }
        self.move_wc(xx, yy);
        let (tx, ty) = match dir {
            1 | 5 => (x + e, y),
            2 | 6 => (x, y + e),
            3 => (x - e, y),
            _ => (x, y - e),
        };
        xx = tx;
        yy = ty;
        self.draw_wc(xx, yy);
        if t != 0.0 {
            if dir % 2 == 1 {
                self.seg_wc((xx, yy - ytik), (xx, yy + ytik));
            } else {
                self.seg_wc((xx - xtik, yy), (xx + xtik, yy));
            }
        }
        self.buffer_off();
    }

    /// `PGERRB`：成批误差棒，`e[i]` 为每个点的误差量。
    pub fn errb(&mut self, dir: i32, x: &[f64], y: &[f64], e: &[f64], t: f64) {
        let n = x.len().min(y.len()).min(e.len());
        if n == 0 || !(1..=6).contains(&dir) {
            return;
        }
        let (xtik, ytik) = self.tickl(t);
        self.buffer_on();
        for i in 0..n {
            let (x0, y0) = (x[i], y[i]);
            let mut xx = x0;
            let mut yy = y0;
            if dir == 5 {
                xx = x0 - e[i];
            } else if dir == 6 {
                yy = y0 - e[i];
            }
            if t != 0.0 {
                if dir == 5 {
                    self.seg_wc((xx, yy - ytik), (xx, yy + ytik));
                } else if dir == 6 {
                    self.seg_wc((xx - xtik, yy), (xx + xtik, yy));
                }
            }
            self.move_wc(xx, yy);
            let (tx, ty) = match dir {
                1 | 5 => (x0 + e[i], y0),
                2 | 6 => (x0, y0 + e[i]),
                3 => (x0 - e[i], y0),
                _ => (x0, y0 - e[i]),
            };
            self.draw_wc(tx, ty);
            if t != 0.0 {
                if dir % 2 == 1 {
                    self.seg_wc((tx, ty - ytik), (tx, ty + ytik));
                } else {
                    self.seg_wc((tx - xtik, ty), (tx + xtik, ty));
                }
            }
        }
        self.buffer_off();
    }

    /// `PGERRX`：横坐标双端误差范围（等价 `PGERRB(5, …)`）。
    pub fn errx(&mut self, x1: &[f64], x2: &[f64], y: &[f64], t: f64) {
        let n = x1.len().min(x2.len()).min(y.len());
        if n == 0 {
            return;
        }
        let xm: Vec<f64> = (0..n).map(|i| 0.5 * (x1[i] + x2[i])).collect();
        let xe: Vec<f64> = (0..n).map(|i| 0.5 * (x2[i] - x1[i]).abs()).collect();
        self.errb(5, &xm, &y[..n], &xe, t);
    }

    /// `PGERRY`：纵坐标双端误差范围（等价 `PGERRB(6, …)`）。
    pub fn erry(&mut self, x: &[f64], y1: &[f64], y2: &[f64], t: f64) {
        let n = x.len().min(y1.len()).min(y2.len());
        if n == 0 {
            return;
        }
        let ym: Vec<f64> = (0..n).map(|i| 0.5 * (y1[i] + y2[i])).collect();
        let ye: Vec<f64> = (0..n).map(|i| 0.5 * (y2[i] - y1[i]).abs()).collect();
        self.errb(6, &x[..n], &ym, &ye, t);
    }

    // ------------------------------------------------------------ 统计图

    /// `PGBIN`：把 `nbin` 个箱值画成阶梯状直方图。
    ///
    /// `center = true` 时 `x[i]` 为箱中心，否则为箱左边界。
    /// 完全照抄 `pgbin.f` 的三段滞动窗口（`GRVCT0(2, .FALSE., 3, TX, TY)`），
    /// 因此输出是与上一段首尾相接的折线。
    pub fn bin(&mut self, x: &[f64], data: &[f64], center: bool) {
        let nbin = x.len().min(data.len());
        if nbin < 2 {
            return;
        }
        self.buffer_on();
        let mut tx = [0.0f64; 3];
        let mut ty = [0.0f64; 3];
        if center {
            tx[1] = (3.0 * x[0] - x[1]) / 2.0;
            ty[1] = data[0];
            tx[2] = (x[0] + x[1]) / 2.0;
            ty[2] = ty[1];
            self.line(&tx[1..3], &ty[1..3], false);
            for i in 1..nbin - 1 {
                tx[0] = tx[2];
                tx[1] = tx[0];
                tx[2] = (x[i] + x[i + 1]) / 2.0;
                ty[0] = ty[2];
                ty[1] = data[i];
                ty[2] = ty[1];
                self.line(&tx, &ty, false);
            }
            tx[0] = tx[2];
            tx[1] = tx[0];
            tx[2] = (3.0 * x[nbin - 1] - x[nbin - 2]) / 2.0;
            ty[0] = ty[2];
            ty[1] = data[nbin - 1];
            ty[2] = ty[1];
            self.line(&tx, &ty, false);
        } else {
            tx[1] = x[0];
            ty[1] = data[0];
            tx[2] = x[1];
            ty[2] = ty[1];
            self.line(&tx[1..3], &ty[1..3], false);
            for i in 1..nbin {
                tx[0] = tx[2];
                tx[1] = tx[0];
                tx[2] = if i == nbin - 1 {
                    2.0 * x[nbin - 1] - x[nbin - 2]
                } else {
                    x[i + 1]
                };
                ty[0] = ty[2];
                ty[1] = data[i];
                ty[2] = ty[1];
                self.line(&tx, &ty, false);
            }
        }
        self.buffer_off();
    }

    /// `PGHIST`：对 `data` 做直方统计并（可选）调用 `PGENV` + `PGBIN`。
    ///
    /// `pgflag`：bit0 = 1 时先画边框（等价原版 `MOD(PGFLAG,2).EQ.0` 取反），
    /// bit1 = 1 时只画阶梯轮廓而不做 `PGENV`。参数非法返回 `false`。
    pub fn hist(&mut self, data: &[f32], datmin: f64, datmax: f64, nbin: i32, pgflag: i32) -> bool {
        if data.is_empty() || datmax <= datmin || !(1..=200).contains(&nbin) {
            self.warn("PGHIST: invalid arguments");
            return false;
        }
        let nb = nbin as usize;
        let mut num = vec![0i64; nb];
        for &v in data {
            let i = (v as f64 - datmin) / (datmax - datmin) * nbin as f64 + 1.0;
            let ib = i as usize; // 向零取整，同 Fortran
            if (1..=nb).contains(&ib) {
                num[ib - 1] += 1;
            }
        }
        let nummax = num.iter().copied().max().unwrap_or(0) as f64;
        let binsiz = (datmax - datmin) / nbin as f64;
        let yhi = crate::axes::nice_interval(1.01 * nummax).0;
        self.buffer_on();
        if pgflag % 2 == 0 {
            self.env(datmin, datmax, 0.0, yhi, 0, 0);
        }
        if pgflag / 2 == 0 {
            // 阶梯填充：每箱一个矩形（顶边 + 两侧短竖线）
            let xs: Vec<f64> = (0..=nb).map(|k| datmin + k as f64 * binsiz).collect();
            let mut ys: Vec<f64> = Vec::with_capacity(nb + 1);
            ys.extend(num.iter().take(nb).map(|&v| v as f64));
            ys.push(0.0);
            self.step(&xs, &ys);
        } else {
            let xs: Vec<f64> = (0..nb)
                .map(|k| datmin + (k as f64 + 0.5) * binsiz)
                .collect();
            let ys: Vec<f64> = num.iter().map(|&v| v as f64).collect();
            self.point(&xs, &ys, false);
        }
        self.buffer_off();
        true
    }

    /// 画阶梯线（`x` 比 `y` 多一个元素），用于直方图轮廓。
    fn step(&mut self, xs: &[f64], ys: &[f64]) {
        let mut px: Vec<f64> = Vec::with_capacity(xs.len() + ys.len());
        let mut py: Vec<f64> = Vec::with_capacity(xs.len() + ys.len());
        px.push(xs[0]);
        py.push(0.0);
        for (i, y) in ys.iter().enumerate() {
            px.push(xs[i]);
            py.push(*y);
            px.push(xs[(i + 1).min(xs.len() - 1)]);
            py.push(*y);
        }
        px.push(xs[xs.len() - 1]);
        py.push(0.0);
        self.line(&px, &py, false);
    }

    // ------------------------------------------------------------ 几何图形

    /// `PGARRO`：从 `(x1,y1)` 指向 `(x2,y2)` 的箭头。
    ///
    /// 完全按 `pgarro.f` 的公式生成箭头四边形，再补一段箭杆；原版用
    /// `PGSFS(PGQAH 的 AHFS)` 临时切换填充样式，结束后恢复。
    pub fn arro(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) {
        let (ahfs, ahang, ahvent) = self.qah();
        let saved_fas = self.qfs();
        self.sfs(ahfs);
        let ch = self.qch() as f64;
        let (xs1, xs2, ys1, ys2) = self.qvsz();
        let dh = ch * (xs2 - xs1).abs().min((ys2 - ys1).abs()) / 40.0;
        let (xl, xr, yb, yt) = self.qwin();
        self.buffer_on();
        self.move_wc(x2, y2);
        let dx = x2 - x1;
        let dy = y2 - y1;
        if dh > 0.0 && (dx != 0.0 || dy != 0.0) && xr != xl && yt != yb {
            let (xv1, xv2, yv1, yv2) = self.qvp_inches();
            let dindx = (xv2 - xv1) / (xr - xl);
            let dindy = (yv2 - yv1) / (yt - yb);
            if dindx != 0.0 && dindy != 0.0 {
                let dhx = dh / dindx;
                let dhy = dh / dindy;
                let xinch = dx * dindx;
                let yinch = dy * dindy;
                let rinch = (xinch * xinch + yinch * yinch).sqrt();
                if rinch > 0.0 {
                    let ca = xinch / rinch;
                    let sa = yinch / rinch;
                    let semang = ahang as f64 / 2.0 / 57.296;
                    let (so, co) = (semang.sin(), -semang.cos());
                    let xp = dhx * (ca * co - sa * so);
                    let yp = dhy * (sa * co + ca * so);
                    let xm = dhx * (ca * co + sa * so);
                    // 原版此处即写作 SA*CO - CA*SO，保持不变以贴合输出
                    let ym = dhy * (sa * co - ca * so);
                    let px = [
                        x2,
                        x2 + xp,
                        x2 + 0.5 * (xp + xm) * (1.0 - ahvent as f64),
                        x2 + xm,
                    ];
                    let py = [
                        y2,
                        y2 + yp,
                        y2 + 0.5 * (yp + ym) * (1.0 - ahvent as f64),
                        y2 + ym,
                    ];
                    self.poly(&px, &py, false);
                    self.move_wc(px[2], py[2]);
                }
            }
        }
        self.draw_wc(x1, y1);
        self.move_wc(x2, y2);
        self.sfs(saved_fas);
        self.buffer_off();
    }

    /// `PGCIRC`：以世界坐标画圆。
    ///
    /// 分段数按 `pgcirc.f`：`NPTS = MAX(8, MIN(72, RADIUS*MAX(XSCL,YSCL)))`，
    /// 角度累加使用原版的 `57.3` 近似。
    pub fn circ(&mut self, xcent: f64, ycent: f64, radius: f64) {
        let radpix = (radius * self.st.scale.xscl.max(self.st.scale.yscl) as f64).round();
        let npts = (radpix as i32).clamp(8, 72);
        let mut xs = Vec::with_capacity(npts as usize);
        let mut ys = Vec::with_capacity(npts as usize);
        for i in 1..=npts {
            let angle = (i as f64) * 360.0 / (npts as f64) / 57.3;
            xs.push(xcent + radius * angle.cos());
            ys.push(ycent + radius * angle.sin());
        }
        self.poly(&xs, &ys, false);
    }

    /// `PGRECT`：矩形，按当前填充样式绘制。
    pub fn rect(&mut self, x1: f64, x2: f64, y1: f64, y2: f64) {
        let fs = self.qfs();
        self.buffer_on();
        let px = [x1, x1, x2, x2];
        let py = [y1, y2, y2, y1];
        match fs {
            2 => {
                // 只画边界：原版先 GRMOVA(X1,Y1)，避免从旧笔位拉出一条无关线
                let xs = [x1, x1, x2, x2, x1];
                let ys = [y1, y2, y2, y1, y1];
                self.move_wc(x1, y1);
                self.line(&xs, &ys, false);
            }
            3 | 4 => {
                // PGHTCH(4, XP, YP, 0.0)[+90.0]：与 PGPOLY 的同分支完全一致，
                // 故直接复用，但 PGRECT 不会末尾置笔
                self.poly_at(&px, &py, false);
            }
            _ => {
                // FAS=1（实心）或设备矩形：等价 GRRECT + PGMOVE(X1,Y1)
                self.fill_rect_wc(x1, x2, y1, y2);
                self.move_wc(x1, y1);
            }
        }
        self.buffer_off();
    }

    /// 以填充矩形的形式落地（用于 `PGRECT` 的 FAS=1 分支）。
    fn fill_rect_wc(&mut self, x1: f64, x2: f64, y1: f64, y2: f64) {
        let a = self.st.wc_to_px(x1, y1);
        let b = self.st.wc_to_px(x2, y2);
        let (x0, x1p) = (a.x.min(b.x), a.x.max(b.x));
        let (y0, y1p) = (a.y.min(b.y), a.y.max(b.y));
        self.flush_line();
        self.emit_clip();
        let ring = vec![
            Pt::new(x0, y0),
            Pt::new(x1p, y0),
            Pt::new(x1p, y1p),
            Pt::new(x0, y1p),
        ];
        let saved = self.st.attrs.fill;
        self.st.attrs.fill = FillStyle::Solid;
        self.list.push(crate::axes::fill_prim(
            &self.st,
            vec![ring],
            self.st.attrs.ci,
        ));
        self.st.attrs.fill = saved;
        self.dirty = true;
    }

    /// `PGPNTS`：逐点指定 marker 符号。`ns` 之后循环使用 `symbol[0]`。
    pub fn pnts(&mut self, x: &[f64], y: &[f64], symbol: &[i32], ns: usize) {
        let n = x.len().min(y.len()).min(symbol.len().max(1));
        if n == 0 {
            return;
        }
        self.buffer_on();
        for i in 0..n {
            let s = if i < ns.min(symbol.len()) {
                symbol[i]
            } else {
                symbol[0]
            };
            let saved = self.st.attrs.mark;
            self.st.attrs.mark = s;
            let p = self.st.wc_to_px(x[i], y[i]);
            self.markers_at(&[p]);
            self.st.attrs.mark = saved;
        }
        self.buffer_off();
    }

    /// `PGPT1`：在单个世界坐标点画当前 marker（并把笔移到该点）。
    pub fn pt1(&mut self, x: f64, y: f64, symbol: i32) {
        let saved = self.st.attrs.mark;
        self.st.attrs.mark = symbol;
        let p = self.st.wc_to_px(x, y);
        self.markers_at(&[p]);
        self.st.attrs.mark = saved;
        self.set_pen(x, y, false);
    }

    /// `PGPT`：以同一符号画 `n` 个点（原版即 `PGPT1` 的循环）。
    pub fn pt(&mut self, x: &[f64], y: &[f64], symbol: i32) {
        let n = x.len().min(y.len());
        for i in 0..n {
            self.pt1(x[i], y[i], symbol);
        }
    }

    /// `PGTICK`：在轴 `(x1,y1)-(x2,y2)` 上画单个刻度（轴本身不画）。
    ///
    /// `v` 为刻度在轴上的分数位置（0..1）；`tikl/tikr` 为刻度线沿轴两侧
    /// 的长度（字符高单位，从端点 1 看向端点 2 的左/右）；`disp` 为标签
    /// 位移（字符高单位，向轴右侧为正）；`orient` 为标签基线相对轴方向
    /// 的旋转角（度）；`label` 非空时画标签。几何逐行对应 `pgtick.f`：
    /// 全部换算以毫米为单位进行，标签对齐按 ORIENT 分档。
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        v: f64,
        tikl: f64,
        tikr: f64,
        disp: f64,
        orient: f64,
        label: &str,
    ) {
        if x1 == x2 && y1 == y2 {
            return;
        }
        // 字符高（毫米，XCH = YCH）与毫米单位视口/窗口
        let (xch, _) = self.qcs(2);
        let (xv1, xv2, yv1, yv2) = self.qvp_units(2);
        let (xw1, xw2, yw1, yw2) = self.qwin();
        let xppm = (xw2 - xw1) / (xv2 - xv1); // 世界单位 / mm
        let yppm = (yw2 - yw1) / (yv2 - yv1);
        // 轴长（mm）与轴相对水平方向的角度
        let lenmm = (((x2 - x1) / xppm).powi(2) + ((y2 - y1) / yppm).powi(2)).sqrt();
        let mut angle = ((y2 - y1) / yppm).atan2((x2 - x1) / xppm) * 57.29577951;
        // 垂直于轴、长度 1 字符高的位移
        let xch = xch as f64;
        let tikx = (y1 - y2) * xch * xppm / (lenmm * yppm);
        let tiky = (x2 - x1) * xch * yppm / (lenmm * xppm);
        let x = x1 + v * (x2 - x1);
        let y = y1 + v * (y2 - y1);
        self.move_wc(x - tikr * tikx, y - tikr * tiky);
        self.draw_to_wc(x + tikl * tikx, y + tikl * tiky);
        if label.trim().is_empty() {
            return;
        }
        // 标签对齐分档：各 ORIENT 区间决定对齐方式与角度/位移补偿
        let mut d = disp;
        let or = orient.rem_euclid(360.0);
        let fjust = if or > 45.0 && or <= 135.0 {
            if d < 0.0 {
                1.0
            } else {
                0.0
            }
        } else if or > 135.0 && or <= 225.0 {
            if d < 0.0 {
                d -= 1.0;
            }
            0.5
        } else if or > 225.0 && or <= 315.0 {
            angle += 90.0;
            if d < 0.0 {
                0.0
            } else {
                1.0
            }
        } else {
            if d > 0.0 {
                d += 1.0;
            }
            0.5
        };
        self.ptxt(
            x - d * tikx,
            y - d * tiky,
            (angle - or) as f32,
            fjust,
            label,
        );
    }

    /// `PGPIXL`：直接以颜色索引画像素块（`ia` 为 `idim x jdim` 主序）。
    ///
    /// 索引 0 视为透明（背景），因此可以叠加。
    #[allow(clippy::too_many_arguments)]
    pub fn pixl(
        &mut self,
        ia: &[i16],
        idim: usize,
        jdim: usize,
        i1: usize,
        i2: usize,
        j1: usize,
        j2: usize,
        x1: f64,
        x2: f64,
        y1: f64,
        y2: f64,
    ) -> bool {
        if i1 == 0 || j1 == 0 || i2 > idim || j2 > jdim || i1 > i2 || j1 > j2 {
            self.warn("PGPIXL: invalid range I1:I2, J1:J2");
            return false;
        }
        let w = i2 - i1 + 1;
        let h = j2 - j1 + 1;
        let mut px = vec![0u8; w * h];
        for (r, j) in (j1..=j2).rev().enumerate() {
            for (c, i) in (i1..=i2).enumerate() {
                px[r * w + c] = ia[(j - 1) * idim + (i - 1)].max(0) as u8;
            }
        }
        let img = match Image::from_data(w, h, px) {
            Some(i) => Arc::new(i),
            None => {
                self.warn("PGPIXL: pixel array length mismatch");
                return false;
            }
        };
        let a = self.st.wc_to_px(x1, y2);
        let b = self.st.wc_to_px(x2, y1);
        self.draw_image(Rect::new(a.x, a.y, b.x, b.y), img, false);
        true
    }

    /// `PGIDEN`：在面板右上角写设备名与日期。
    ///
    /// `user` 为要显示的标识文本（对应原版的 `GRUSER`）。
    pub fn iden(&mut self, user: &str) {
        self.buffer_on();
        let (cf, ci, lw) = (self.st.attrs.font, self.st.attrs.ci, self.st.attrs.lwidth);
        let ch = self.qch();
        self.scf(1);
        self.sci(1);
        self.slw(1);
        self.sch(0.6);
        let text = format!("{user} {}", crate::inquire::timestamp());
        let d = self.measure(&text);
        let (xoff, xlen, yoff, ylen) = (
            self.st.geom.xoff,
            self.st.geom.xlen,
            self.st.geom.yoff,
            self.st.geom.ylen,
        );
        let x = xoff + xlen - d - 2.0;
        let y = yoff + 2.0 + ylen / 130.0;
        self.text_dc(x, y, 0.0, 0.0, &text);
        self.scf(cf as i32);
        self.sci(ci as i32);
        self.slw(lw as i32);
        self.sch(ch);
        self.buffer_off();
    }

    // ------------------------------------------------------------ 属性栈

    /// 捕获当前可保存的属性（`PGSAVE` 的入栈项）。
    pub fn snapshot(&self) -> SavedAttrs {
        SavedAttrs {
            font: self.st.attrs.font,
            ch: self.qch(),
            ci: self.qci(),
            fs: self.qfs(),
            ls: self.qls(),
            lw: self.qlw(),
            pen: self.st.dc_to_wc(self.st.pen),
            ah: self.qah(),
            tbg: self.st.attrs.text_bg as i32,
            hs: self.qhs(),
            clip: self.qclip(),
        }
    }

    /// 恢复一组属性（`PGUNSA` 的出栈项）。
    pub fn restore(&mut self, a: &SavedAttrs) {
        self.scf(a.font as i32);
        self.sch(a.ch);
        self.sci(a.ci);
        self.fass(a.fs);
        self.sls(a.ls);
        self.slw(a.lw);
        self.move_wc(a.pen.0, a.pen.1);
        self.sah(a.ah.0, a.ah.1, a.ah.2);
        self.stbg(a.tbg);
        self.shs(a.hs.0, a.hs.1, a.hs.2);
        self.clip(a.clip);
    }

    /// `PGSAVE`：把当前属性压入设备内部栈（最多 20 层，超出报警）。
    pub fn save(&mut self) {
        if self.saved.len() >= 20 {
            self.warn("Too many unmatched calls to PGSAVE");
            return;
        }
        let s = self.snapshot();
        self.saved.push(s);
    }

    /// `PGUNSA`：弹出并恢复属性。栈空时报警。
    pub fn unsave(&mut self) {
        match self.saved.pop() {
            Some(a) => self.restore(&a),
            None => self.warn("PGUNSA: nothing has been saved"),
        }
    }

    /// 当前 `PGSAVE` 栈深度。
    pub fn save_depth(&self) -> usize {
        self.saved.len()
    }

    // ------------------------------------------------------------ 内部小工具

    /// 视口边界（英寸，相对页面原点）。
    fn qvp_inches(&self) -> (f64, f64, f64, f64) {
        let g = &self.st.geom;
        (
            g.xoff as f64 / g.xpin as f64,
            (g.xoff + g.xlen) as f64 / g.xpin as f64,
            g.yoff as f64 / g.ypin as f64,
            (g.yoff + g.ylen) as f64 / g.ypin as f64,
        )
    }

    /// `PGMOVE`：置当前笔位置（世界坐标），不画线。
    pub fn move_wc(&mut self, x: f64, y: f64) {
        self.set_pen(x, y, false);
    }

    /// `PGDRAW`（世界坐标）。
    fn draw_wc(&mut self, x: f64, y: f64) {
        let from = self.st.dc_to_wc(self.st.pen);
        self.line(&[from.0, x], &[from.1, y], false);
    }

    /// 画一条世界坐标线段（不改变笔位置）。
    fn seg_wc(&mut self, a: (f64, f64), b: (f64, f64)) {
        self.line(&[a.0, b.0], &[a.1, b.1], false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{Caps, Prim, RenderCtx};

    #[derive(Default)]
    struct Rec {
        prims: Vec<Prim>,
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
        // 把 PGENV 画框产生的图元先提交，后续用例才能用 prims.len() 作差
        d.update().unwrap();
        d
    }

    fn strokes(d: &PlotDevice<Rec>) -> usize {
        d.drv
            .prims
            .iter()
            .filter(|p| matches!(p, Prim::Stroke { .. }))
            .count()
    }
    fn fills(d: &PlotDevice<Rec>) -> usize {
        d.drv
            .prims
            .iter()
            .filter(|p| matches!(p, Prim::Fill { .. }))
            .count()
    }

    #[test]
    fn tickl_uses_xsp_for_both_axes() {
        let d = dev();
        let (xl, yl) = d.tickl(1.0);
        let (xs, ys) = (d.st.scale.xscl as f64, d.st.scale.yscl as f64);
        let xsp = d.st.xsp() as f64;
        assert!((xl - xsp * 0.15 / xs).abs() < 1e-12);
        // 注意：y 方向的分子同样使用 PGXSP（原版行为）
        assert!((yl - xsp * 0.15 / ys).abs() < 1e-12);
        assert!(xl != yl, "非方形视口下两向不等");
        // T=0 不产生长度
        assert_eq!(d.tickl(0.0), (0.0, 0.0));
    }

    #[test]
    fn pt_marks_each_point_and_moves_pen() {
        let mut d = dev();
        let n0 = d.drv.prims.len();
        d.pt(&[1.0, 5.0, 9.0], &[1.0, 5.0, 9.0], 2);
        d.update().unwrap();
        assert!(d.drv.prims.len() > n0, "每点应产生 marker 图元");
        let (x, y) = d.qpos();
        assert!(
            (x - 9.0).abs() < 1e-5 && (y - 9.0).abs() < 1e-5,
            "笔停在最后一点: ({x},{y})"
        );
    }

    #[test]
    fn tick_degenerate_axis_is_noop() {
        let mut d = dev();
        let n0 = d.drv.prims.len();
        d.tick(3.0, 4.0, 3.0, 4.0, 0.5, 0.5, 0.5, 1.0, 0.0, "x");
        assert_eq!(d.drv.prims.len(), n0, "两端重合的轴不画");
    }

    #[test]
    fn tick_draws_mark_and_optional_label() {
        let mut d = dev();
        let n0 = d.drv.prims.len();
        d.tick(0.0, 5.0, 10.0, 5.0, 0.5, 0.5, 0.5, 1.2, 0.0, "5");
        d.update().unwrap();
        assert!(d.drv.prims.len() > n0, "刻度线 + 标签字形应落地");
        let with_label = d.drv.prims.len();
        // 空白标签：只画刻度线
        let mut e = dev();
        let n1 = e.drv.prims.len();
        e.tick(0.0, 5.0, 10.0, 5.0, 0.5, 0.5, 0.5, 1.2, 0.0, "   ");
        e.update().unwrap();
        assert!(e.drv.prims.len() > n1, "刻度线仍应画出");
        assert!(e.drv.prims.len() < with_label, "空标签比带标签少字形");
        // 刻度线两端关于轴对称（TIKL = TIKR = 0.5 字符高）
        // 注意：图元 pts 是光栅坐标（y 向下），需用 wc_to_px 而非 wc_to_dc
        if let Some(Prim::Stroke { pts, .. }) = e.drv.prims.get(n1) {
            // line() 会从当前笔位置续接，可能与首点重复；取首尾两端算中点
            let mid = (pts[0].y + pts[pts.len() - 1].y) / 2.0;
            let want = e.st.wc_to_px(0.0, 5.0).y;
            assert!(
                (mid - want).abs() < 1.5,
                "刻度线应关于轴对称: {mid} vs {want}"
            );
        } else {
            panic!("第一条图元应为刻度线");
        }
    }

    #[test]
    fn err1_draws_bar_and_caps() {
        let mut d = dev();
        let n = d.drv.prims.len();
        d.err1(1, 5.0, 5.0, 1.0, 1.0);
        d.update().unwrap();
        // 单侧棒：主线 + 末端帽 = 2 段
        assert_eq!(d.drv.prims.len() - n, 2);
        // 双侧棒（DIR=5）：起始帽 + 主线 + 末端帽 = 3 段
        let m = d.drv.prims.len();
        d.err1(5, 5.0, 5.0, 1.0, 1.0);
        d.update().unwrap();
        assert_eq!(d.drv.prims.len() - m, 3);
        // T=0 时只画主线
        let k = d.drv.prims.len();
        d.err1(6, 5.0, 5.0, 1.0, 0.0);
        d.update().unwrap();
        assert_eq!(d.drv.prims.len() - k, 1);
    }

    #[test]
    fn err1_rejects_bad_dir() {
        let mut d = dev();
        let n = d.drv.prims.len();
        d.err1(0, 1.0, 1.0, 1.0, 1.0);
        d.err1(7, 1.0, 1.0, 1.0, 1.0);
        d.update().unwrap();
        assert_eq!(d.drv.prims.len(), n);
    }

    #[test]
    fn errb_batch_matches_single() {
        let mut d = dev();
        let n = d.drv.prims.len();
        d.errb(2, &[2.0, 4.0], &[2.0, 4.0], &[0.5, 0.5], 0.0);
        d.update().unwrap();
        // T=0 时只有 2 根竖线
        assert_eq!(d.drv.prims.len() - n, 2);
        assert!(d.drv.prims[n..]
            .iter()
            .all(|p| matches!(p, Prim::Stroke { .. })));
        // 与逐个调用 PGERR1 的结果一致
        let mut e = dev();
        let m = e.drv.prims.len();
        e.err1(2, 2.0, 2.0, 0.5, 0.0);
        e.err1(2, 4.0, 4.0, 0.5, 0.0);
        e.update().unwrap();
        assert_eq!(e.drv.prims.len() - m, 2);
    }

    #[test]
    fn errb_with_caps_draws_three_ticks() {
        let mut d = dev();
        let n = d.drv.prims.len();
        d.errb(5, &[3.0], &[3.0], &[1.0], 1.0);
        d.update().unwrap();
        assert_eq!(d.drv.prims.len() - n, 3, "左帽 + 主线 + 右帽");
        // 非法 dir / 空数组不产生任何图元
        let m = d.drv.prims.len();
        d.errb(9, &[3.0], &[3.0], &[1.0], 1.0);
        d.errb(1, &[], &[], &[], 1.0);
        d.update().unwrap();
        assert_eq!(d.drv.prims.len(), m);
    }

    #[test]
    fn errx_erry_use_two_sided_dirs() {
        let mut d = dev();
        d.errx(&[1.0, 2.0], &[3.0, 4.0], &[1.0, 2.0], 0.0);
        d.erry(&[1.0, 2.0], &[0.5, 1.0], &[1.5, 3.0], 0.0);
        d.update().unwrap();
        assert!(strokes(&d) >= 4, "两条水平 + 两条垂直");
    }

    #[test]
    fn bin_steps_across_bins() {
        let mut d = dev();
        let n = strokes(&d);
        d.bin(&[0.0, 1.0, 2.0, 3.0], &[1.0, 3.0, 2.0], true);
        d.update().unwrap();
        assert!(strokes(&d) > n, "阶梯应落地");
    }

    #[test]
    fn bin_needs_two_bins() {
        let mut d = dev();
        let n = d.drv.prims.len();
        d.bin(&[0.0], &[1.0], true);
        d.update().unwrap();
        assert_eq!(d.drv.prims.len(), n);
    }

    #[test]
    fn hist_validates_and_draws() {
        let mut d = dev();
        let data: Vec<f32> = (0..100).map(|i| (i % 10) as f32).collect();
        assert!(d.hist(&data, 0.0, 10.0, 10, 0));
        assert!(!d.hist(&data, 10.0, 0.0, 10, 0), "反转范围非法");
        assert!(!d.hist(&data, 0.0, 10.0, 0, 0), "箱数非法");
        assert!(!d.hist(&data, 0.0, 10.0, 300, 0), "箱数越界");
    }

    #[test]
    fn arro_makes_polygon_and_shaft() {
        let mut d = dev();
        let n = d.drv.prims.len();
        d.arro(1.0, 1.0, 5.0, 5.0);
        d.update().unwrap();
        let new = &d.drv.prims[n..];
        assert!(
            new.iter().any(|p| matches!(p, Prim::Fill { .. })),
            "箭头应为多边形"
        );
        assert!(
            new.iter().any(|p| matches!(p, Prim::Stroke { .. })),
            "箭杆应为线段"
        );
    }

    #[test]
    fn arro_degenerate_direction_has_no_head() {
        let mut d = dev();
        let n = fills(&d);
        d.arro(3.0, 3.0, 3.0, 3.0);
        d.update().unwrap();
        assert_eq!(fills(&d) - n, 0, "零长度箭头不应产生箭头多边形");
    }

    #[test]
    fn circ_point_count_scales_with_radius() {
        let mut d = dev();
        let n = d.drv.prims.len();
        d.circ(5.0, 5.0, 2.0);
        d.update().unwrap();
        let p = &d.drv.prims[n];
        match p {
            Prim::Fill { rings, .. } => {
                // NPTS = MAX(8, MIN(72, RADIUS*MAX(XSCL,YSCL)))；PGPOL 会补一个闭合点
                let radpix = (2.0 * d.st.scale.xscl.max(d.st.scale.yscl) as f64).round() as i32;
                let npts = radpix.clamp(8, 72) as usize;
                assert_eq!(npts, 72, "本例应触到上限");
                assert_eq!(rings[0].len(), npts + 1);
                assert_eq!(rings[0].first(), rings[0].last());
            }
            _ => panic!("圆应按当前填充样式落地"),
        }
    }

    #[test]
    fn rect_respects_fill_styles() {
        let mut d = dev();
        d.sfs(2);
        let n = d.drv.prims.len();
        d.rect(1.0, 2.0, 1.0, 3.0);
        d.update().unwrap();
        assert!(
            matches!(d.drv.prims[n], Prim::Stroke { .. }),
            "FAS=2 只画边界"
        );

        let m = d.drv.prims.len();
        d.sfs(1);
        d.rect(4.0, 6.0, 4.0, 6.0);
        d.update().unwrap();
        assert!(matches!(d.drv.prims[m], Prim::Fill { .. }), "FAS=1 填充");
    }

    #[test]
    fn pnts_cycles_symbol() {
        let mut d = dev();
        let n = d.drv.prims.len();
        d.pnts(&[1.0, 2.0, 3.0], &[1.0, 2.0, 3.0], &[2, 4], 2);
        d.update().unwrap();
        assert!(d.drv.prims.len() - n >= 3, "三个点都要有标记");
    }

    #[test]
    fn pixl_validates_range() {
        let mut d = dev();
        let ia = vec![1i16; 4 * 3];
        assert!(d.pixl(&ia, 4, 3, 1, 4, 1, 3, 0.0, 4.0, 0.0, 3.0));
        assert!(!d.pixl(&ia, 4, 3, 1, 5, 1, 3, 0.0, 4.0, 0.0, 3.0));
        assert!(!d.pixl(&ia, 4, 3, 3, 1, 1, 3, 0.0, 4.0, 0.0, 3.0));
    }

    #[test]
    fn save_unsave_roundtrip() {
        let mut d = dev();
        d.sci(2);
        d.slw(3);
        d.sls(2);
        d.save();
        assert_eq!(d.save_depth(), 1);
        d.sci(5);
        d.slw(1);
        d.sls(1);
        d.unsave();
        assert_eq!(d.save_depth(), 0);
        assert_eq!(d.qci(), 2);
        assert_eq!(d.qlw(), 3);
        assert_eq!(d.qls(), 2);
    }

    #[test]
    fn unsave_on_empty_stack_warns() {
        let mut d = dev();
        assert_eq!(d.save_depth(), 0);
        d.clear_warnings();
        d.unsave();
        assert_eq!(d.save_depth(), 0);
        assert_eq!(
            d.warnings(),
            vec!["PGUNSA: nothing has been saved".to_string()]
        );
    }

    #[test]
    fn iden_writes_top_right() {
        let mut d = dev();
        let n = d.drv.prims.len();
        d.iden("/PNG");
        d.update().unwrap();
        assert!(d.drv.prims.len() > n, "标识行应产生笔画");
        // 不应改变长期属性
        assert_eq!(d.qci(), 1);
        assert_eq!(d.qcf(), 1);
        assert!((d.qch() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn rect_hatch_styles_emit_fills() {
        let mut d = dev();
        d.sfs(3);
        let n = fills(&d);
        d.rect(1.0, 2.0, 1.0, 3.0);
        d.update().unwrap();
        assert_eq!(fills(&d) - n, 1, "FAS=3 应产生 1 个阴影填充");
        // 角度应被重置，不影响后续 PGSHS 设置
        assert_eq!(d.qhs().0, 45.0);

        d.sfs(4);
        let m = fills(&d);
        d.rect(5.0, 6.0, 5.0, 6.0);
        d.update().unwrap();
        assert_eq!(fills(&d) - m, 2, "FAS=4 十字阴影两轮");
    }

    #[test]
    fn sfs_validates_and_qfs_reports() {
        let mut d = dev();
        // 原版 PGSFS：1..4 合法，其余报警并取 2
        assert!(d.sfs(3));
        assert_eq!(d.qfs(), 3);
        assert!(!d.sfs(7));
        assert_eq!(d.qfs(), 2);
        assert!(!d.sfs(0));
        assert_eq!(d.qfs(), 2);
        // GR 层编号与 PGFAS 不同（1..5）
        d.fass(5);
        assert_eq!(d.grfas(), 5);
        assert_eq!(d.qfs(), 2, "PGQFS 不受 GRFAS 影响");
    }

    #[test]
    fn sah_qah_uses_pgfas_numbering() {
        let mut d = dev();
        // PGSAH 默认 1=实心；非 1 一律归为 2=轮廓
        assert_eq!(d.qah().0, 1);
        d.sah(2, 60.0, 0.4);
        assert_eq!(d.qah(), (2, 60.0, 0.4));
        d.sah(9, 45.0, 0.3);
        assert_eq!(d.qah().0, 2, "AHFS 只允许 1/2");
        // 箭头样式靠 PGSFS 生效，不改变用户当前的 PGFAS
        d.sfs(1);
        d.arro(1.0, 1.0, 5.0, 5.0);
        assert_eq!(d.qfs(), 1);
    }

    #[test]
    fn snapshot_restore_is_exact() {
        let mut d = dev();
        d.sci(3);
        d.sch(1.5);
        d.sls(2);
        d.shs(30.0, 0.7, 0.2);
        d.clip(false);
        let snap = d.snapshot();
        d.sci(1);
        d.sch(1.0);
        d.sls(1);
        d.shs(45.0, 0.5, 0.0);
        d.clip(true);
        d.restore(&snap);
        assert_eq!(d.qci(), 3);
        assert!((d.qch() - 1.5).abs() < 1e-5);
        assert_eq!(d.qls(), 2);
        assert_eq!(d.qhs(), (30.0, 0.7, 0.2));
        assert!(!d.qclip());
    }

    #[test]
    fn save_stack_caps_at_twenty() {
        let mut d = dev();
        for _ in 0..20 {
            d.save();
        }
        assert_eq!(d.save_depth(), 20);
        d.save();
        assert_eq!(d.save_depth(), 20, "第 21 次应被拒绝");
        for _ in 0..20 {
            d.unsave();
        }
        assert_eq!(d.save_depth(), 0);
    }
}
