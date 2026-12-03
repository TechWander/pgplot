//! 视口 / 窗口 / 页面 / 面板控制，对应 `PGENV`/`PGSWIN`/`PGWNAD`/`PGVSTD`/
//! `PGVSIZ`/`PGVPAS`/`PGSVP`/`PGWIND`/`PGSUBP`/`PGPANI`/`PGPAP`/`PGLAB` 等。

use std::env::var;

use crate::axes;
use crate::device::PlotDevice;
use crate::driver::Driver;

/// 视口/窗口设置的结果状态。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SetWin {
    /// 成功
    Ok,
    /// 参数非法（原版发 `GRWARN` 并保持原窗口）
    Invalid(&'static str),
}

impl<D: Driver> PlotDevice<D> {
    // ------------------------------------------------------------ 视口

    /// `PGVSIZ`：以**英寸**设定视口（相对面板原点）。
    pub fn vsiz(&mut self, xleft: f32, xright: f32, ybot: f32, ytop: f32) -> SetWin {
        if xleft >= xright || ybot >= ytop {
            return SetWin::Invalid("PGVSIZ ignored: invalid arguments");
        }
        let g = &mut self.st.geom;
        let xlen = (xright - xleft) * g.xpin;
        let ylen = (ytop - ybot) * g.ypin;
        let xvp = xleft * g.xpin;
        let yvp = ybot * g.ypin;
        g.set_viewport(xvp, yvp, xlen, ylen);
        self.st.recalc_scale();
        self.reset_clip();
        SetWin::Ok
    }

    /// `PGVPAS`：以**归一化设备坐标**（0..1，整页）设定视口。
    pub fn vpas(&mut self, xleft: f32, xright: f32, ybot: f32, ytop: f32) -> SetWin {
        let g = &self.st.geom;
        self.vsiz(
            xleft * g.page_w / g.xpin,
            xright * g.page_w / g.xpin,
            ybot * g.page_h / g.ypin,
            ytop * g.page_h / g.ypin,
        )
    }

    /// `PGSVP`：以**归一化子页坐标**（0..1，当前面板）设定视口。
    pub fn svp(&mut self, xleft: f32, xright: f32, ybot: f32, ytop: f32) -> SetWin {
        let g = &self.st.geom;
        self.vsiz(
            xleft * g.panel_w / g.xpin,
            xright * g.panel_w / g.xpin,
            ybot * g.panel_h / g.ypin,
            ytop * g.panel_h / g.ypin,
        )
    }

    /// `PGVSTD`：标准视口——四周留出 4 个字符高度的边距。
    pub fn vstd(&mut self) {
        let (xpin, ypin) = (self.st.geom.xpin, self.st.geom.ypin);
        let (pw, ph) = (self.st.geom.panel_w, self.st.geom.panel_h);
        let r = 4.0 * self.st.ysp();
        self.vsiz(
            r / xpin,
            (r + pw - 2.0 * r) / xpin,
            r / ypin,
            (r + ph - 2.0 * r) / ypin,
        );
    }

    // ------------------------------------------------------------ 窗口

    /// `PGSWIN`：设定世界窗口（视口映射到的数据范围）。
    pub fn swin(&mut self, x1: f64, x2: f64, y1: f64, y2: f64) -> SetWin {
        if x1 == x2 {
            return SetWin::Invalid("invalid x limits in PGSWIN: X1 = X2");
        }
        if y1 == y2 {
            return SetWin::Invalid("invalid y limits in PGSWIN: Y1 = Y2");
        }
        self.st.win.xblc = x1 as f32;
        self.st.win.xtrc = x2 as f32;
        self.st.win.yblc = y1 as f32;
        self.st.win.ytrc = y2 as f32;
        self.st.recalc_scale();
        self.reset_clip();
        SetWin::Ok
    }

    /// `PGWNAD`：等比例窗口——缩小视口使世界单位在 x/y 方向物理长度一致。
    ///
    /// 严格照抄原版：`SCALE = MIN(XLEN/|X2-X1|/XPIN, YLEN/|Y2-Y1|/YPIN)`，
    /// 视口按新尺寸居中收缩。
    pub fn wnad(&mut self, x1: f64, x2: f64, y1: f64, y2: f64) -> SetWin {
        if x1 == x2 {
            return SetWin::Invalid("invalid x limits in PGWNAD: X1 = X2");
        }
        if y1 == y2 {
            return SetWin::Invalid("invalid y limits in PGWNAD: Y1 = Y2");
        }
        let g = &self.st.geom;
        let scale = (g.xlen as f64 / (x2 - x1).abs() / g.xpin as f64)
            .min(g.ylen as f64 / (y2 - y1).abs() / g.ypin as f64);
        let xscl = scale * g.xpin as f64;
        let yscl = scale * g.ypin as f64;
        let (oxlen, oylen) = (g.xlen, g.ylen);
        let nxlen = (xscl * (x2 - x1).abs()) as f32;
        let nylen = (yscl * (y2 - y1).abs()) as f32;
        let (xvp, yvp) = (g.xvp + 0.5 * (oxlen - nxlen), g.yvp + 0.5 * (oylen - nylen));
        // 先设窗口，再设视口（PGWNAD 结尾调用 PGSWIN）
        self.st.win.xblc = x1 as f32;
        self.st.win.xtrc = x2 as f32;
        self.st.win.yblc = y1 as f32;
        self.st.win.ytrc = y2 as f32;
        let g = &mut self.st.geom;
        g.xlen = nxlen;
        g.ylen = nylen;
        g.xvp = xvp;
        g.yvp = yvp;
        g.recalc_offsets();
        self.st.recalc_scale();
        self.reset_clip();
        SetWin::Ok
    }

    /// `PGWIND`：设定窗口并立即画框（等价 `PGSWIN` + `PGBOX`）。
    pub fn wind(&mut self, x1: f64, x2: f64, y1: f64, y2: f64) {
        if self.swin(x1, x2, y1, y2) == SetWin::Ok {
            self.box_("BCNST", 0.0, 0, "BCNST", 0.0, 0);
        }
    }

    /// `PGQWIN`。
    pub fn qwin(&self) -> (f64, f64, f64, f64) {
        (
            self.st.win.xblc as f64,
            self.st.win.xtrc as f64,
            self.st.win.yblc as f64,
            self.st.win.ytrc as f64,
        )
    }

    /// `PGQVP(0)`：视口相对**当前面板**的归一化边界。
    pub fn qvp(&self) -> (f64, f64, f64, f64) {
        let g = &self.st.geom;
        (
            g.xvp as f64 / g.panel_w as f64,
            (g.xvp + g.xlen) as f64 / g.panel_w as f64,
            g.yvp as f64 / g.panel_h as f64,
            (g.yvp + g.ylen) as f64 / g.panel_h as f64,
        )
    }

    /// `PGQVP(UNITS)`：`0`=相对面板，`1`=英寸，`2`=毫米，`3`=绝对设备像素。
    pub fn qvp_units(&self, units: i32) -> (f64, f64, f64, f64) {
        let g = &self.st.geom;
        let (sx, sy) = match units {
            1 => (g.xpin as f64, g.ypin as f64),
            2 => (g.xpin as f64 / 25.4, g.ypin as f64 / 25.4),
            3 => (1.0, 1.0),
            _ => (g.panel_w as f64, g.panel_h as f64),
        };
        (
            g.xvp as f64 / sx,
            (g.xvp + g.xlen) as f64 / sx,
            g.yvp as f64 / sy,
            (g.yvp + g.ylen) as f64 / sy,
        )
    }

    /// `PGQVSZ`：返回视口的英寸边界（相对面板原点，同 `PGVSIZ`）。
    pub fn qvsz(&self) -> (f64, f64, f64, f64) {
        let g = &self.st.geom;
        (
            g.xvp as f64 / g.xpin as f64,
            (g.xvp + g.xlen) as f64 / g.xpin as f64,
            g.yvp as f64 / g.ypin as f64,
            (g.yvp + g.ylen) as f64 / g.ypin as f64,
        )
    }

    /// `PGQVSZ(UNITS)`：带单位的视口边界。
    ///
    /// `units`：`0`=归一化（以视图表面总尺寸为基准 0..1）、`1`=英寸、
    /// `2`=毫米、`3`=像素；其余值回落归一化（与原版缺省一致）。
    pub fn qvsz_units(&self, units: i32) -> (f64, f64, f64, f64) {
        let g = &self.st.geom;
        let (a, b, c, d) = self.qvsz();
        match units {
            1 => (a, b, c, d),
            2 => (a * 25.4, b * 25.4, c * 25.4, d * 25.4),
            3 => {
                let (xp, yp) = (g.xpin as f64, g.ypin as f64);
                (a * xp, b * xp, c * yp, d * yp)
            }
            _ => {
                let (w, h) = (
                    g.page_w as f64 / g.xpin as f64,
                    g.page_h as f64 / g.ypin as f64,
                );
                (a / w, b / w, c / h, d / h)
            }
        }
    }

    // ------------------------------------------------------------ PGENV

    /// `PGENV`：`PGPAGE` + `PGVSTD` + 设窗口 + `PGBOX`。
    ///
    /// `just == 1` 时调用 `PGWNAD`（等比例），否则 `PGSWIN`。
    /// `axis` 语义与原版一致：`-2/-1/0/1/2/10/20/30`，其他值报警并退回
    /// `"BCNST"`。`xmin == xmax`（或 y）时报警并保持原窗口。
    pub fn env(&mut self, xmin: f64, xmax: f64, ymin: f64, ymax: f64, just: i32, axis: i32) {
        self.advance();
        self.vstd();
        if xmin == xmax {
            self.warn("invalid x limits in PGENV: XMIN = XMAX.");
            return;
        }
        if ymin == ymax {
            self.warn("invalid y limits in PGENV: YMIN = YMAX.");
            return;
        }
        if just == 1 {
            self.wnad(xmin, xmax, ymin, ymax);
        } else if self.swin(xmin, xmax, ymin, ymax) != SetWin::Ok {
            return;
        }
        let (xs, ys) = axis_opt_strings(axis);
        let (xs, ys) = if xs == "?" {
            self.warn("PGENV: illegal AXIS argument.");
            ("BCNST", "BCNST")
        } else {
            (xs, ys)
        };
        self.box_(xs, 0.0, 0, ys, 0.0, 0);
    }

    /// 扩展接口：用 `note_data` 累积的数据范围（各留 5% 余量）自动缩放。
    ///
    /// 原版的 `PGAH`/`PGQAH` 只提供范围查询，不驱动 `PGENV`；这里作为
    /// Rust 原生接口的便利函数提供。
    pub fn env_auto(&mut self, just: i32, axis: i32) {
        match self.st.extent {
            Some((a, b, c, d)) if b > a && d > c => {
                let dx = (b - a) * 0.05;
                let dy = (d - c) * 0.05;
                self.env(a - dx, b + dx, c - dy, d + dy, just, axis);
            }
            _ => {
                self.advance();
                self.warn("no data range accumulated for automatic scaling");
            }
        }
    }

    /// 记录一条警告（原版 `GRWARN` 写 stderr；同时留在 [`State::warns`]）。
    pub fn warn(&self, msg: &str) {
        eprintln!("pgpl: {msg}");
        self.st.warns.borrow_mut().push(msg.to_string());
    }

    /// 取回已记录的告警副本。
    pub fn warnings(&self) -> Vec<String> {
        self.st.warns.borrow().clone()
    }

    /// 清空告警记录。
    pub fn clear_warnings(&self) {
        self.st.warns.borrow_mut().clear();
    }

    // ------------------------------------------------------------ 页面 / 面板

    /// `PGSUBP`：把视图表面划分为 `nx x ny` 个面板。
    ///
    /// 与原版一致：`nxsub >= 0` 时按行优先（从左到右、自上而下）推进，
    /// `nxsub < 0` 时按列优先；面板数取 `max(|值|, 1)`。调用后当前面板
    /// 被置为最后一个，因此下一次 `PGPAGE` 会换到新页面的第一个面板。
    pub fn subp(&mut self, nxsub: i32, nysub: i32) -> (i32, i32) {
        let (nx, ny) = (nxsub.abs().max(1), nysub.abs().max(1));
        let g = &mut self.st.geom;
        g.row_order = nxsub >= 0;
        g.nx = nx;
        g.ny = ny;
        g.recalc_panel();
        g.nxc = nx;
        g.nyc = ny;
        g.recalc_offsets();
        self.st.recalc_scale();
        self.reset_clip();
        (nx, ny)
    }

    /// `PGQSUB`。
    pub fn qsub(&self) -> (i32, i32) {
        (self.st.geom.nx, self.st.geom.ny)
    }

    /// `PGPANI`：直接跳到指定面板（列优先或行优先由 `PGPAP` 决定）。
    pub fn pani(&mut self, nxc: i32, nyc: i32) {
        self.st.geom.nxc = nxc.clamp(1, self.st.geom.nx);
        self.st.geom.nyc = nyc.clamp(1, self.st.geom.ny);
        self.st.geom.recalc_offsets();
        self.st.recalc_scale();
        self.reset_clip();
    }

    /// `PGQPNL`。
    pub fn qpanel(&self) -> (i32, i32, i32, i32) {
        let g = &self.st.geom;
        (g.nxc, g.nyc, g.nx, g.ny)
    }

    /// `PGADVANCE`/`PGPAGE`：前进一个面板，绕回时换页。
    ///
    /// 严格照抄 `pgpage.f`：行优先先增列后增行，列优先相反；绕回
    /// `(1,1)` 时向设备请求新页，并在未固定面板尺寸时刷新视图表面大小。
    pub fn advance(&mut self) {
        let g = &mut self.st.geom;
        if g.row_order {
            g.nxc += 1;
            if g.nxc > g.nx {
                g.nxc = 1;
                g.nyc += 1;
                if g.nyc > g.ny {
                    g.nyc = 1;
                }
            }
        } else {
            g.nyc += 1;
            if g.nyc > g.ny {
                g.nyc = 1;
                g.nxc += 1;
                if g.nxc > g.nx {
                    g.nxc = 1;
                }
            }
        }
        let wrapped = g.nxc == 1 && g.nyc == 1;
        let fixed = self.st.panel_fixed;
        if wrapped {
            let _ = self.page();
            if !fixed {
                let (w, h) = self.drv.page_size();
                let (xpin, ypin) = self.drv.dpi();
                let g = &mut self.st.geom;
                g.page_w = w as f32;
                g.page_h = h as f32;
                g.xpin = xpin;
                g.ypin = ypin;
                g.recalc_panel();
            }
        }
        let g = &mut self.st.geom;
        g.recalc_offsets();
        self.st.recalc_scale();
        self.reset_clip();
    }

    /// `PGPAP`：按英寸设定视图表面（"纸张"）宽度与宽高比。
    ///
    /// `width == 0.0` 表示取满足 `aspect` 的最大可用尺寸；`aspect <= 0`
    /// 或 `width < 0` 时报错并忽略（对应原版 `GRWARN`）。完成后按原版
    /// 语义重算面板尺寸、置字符高度为 1、套用标准视口。
    pub fn pap(&mut self, width: f32, aspect: f32) -> SetWin {
        if width < 0.0 || aspect <= 0.0 {
            return SetWin::Invalid("PGPAP ignored: invalid arguments");
        }
        let (xpin, ypin) = (self.st.geom.xpin, self.st.geom.ypin);
        let (wdef, hdef) = (self.st.geom.page_w / xpin, self.st.geom.page_h / ypin);
        let (mut wreq, mut hreq) = if width > 0.0 {
            (width, width * aspect)
        } else {
            let mut w = wdef;
            let mut h = wdef * aspect;
            if h > hdef {
                w = hdef / aspect;
                h = hdef;
            }
            (w, h)
        };
        // 驱动若报告更大的可用视图表面（XSMAX/YSMAX），以其为上限
        let (wmax, hmax) = self.drv.max_surface();
        let (wmax, hmax) = (wmax / xpin, hmax / ypin);
        if wmax > 0.0 && wreq > wmax {
            wreq = wmax;
            hreq = wmax * aspect;
        }
        if hmax > 0.0 && hreq > hmax {
            wreq = hmax / aspect;
            hreq = hmax;
        }
        self.st.panel_fixed = true;
        {
            let g = &mut self.st.geom;
            g.page_w = wreq * xpin;
            g.page_h = hreq * ypin;
            let (nx, ny) = (g.nx, g.ny);
            g.recalc_panel();
            g.nxc = nx;
            g.nyc = ny;
            g.recalc_offsets();
        }
        self.st.recalc_scale();
        self.sch(1.0);
        self.vstd();
        self.reset_clip();
        SetWin::Ok
    }

    /// 查询当前视图表面尺寸（英寸）。
    pub fn view_surface(&self) -> (f32, f32) {
        let g = &self.st.geom;
        (g.page_w / g.xpin, g.page_h / g.ypin)
    }

    /// `PGQ PAP`：查询面板尺寸（英寸）。
    pub fn qpap(&self) -> (f32, f32) {
        let g = &self.st.geom;
        (g.panel_w / g.xpin, g.panel_h / g.ypin)
    }

    // ------------------------------------------------------------ 标签

    /// `PGLAB`：设定 x/y 轴与页面顶部标签。传空串表示不修改。
    pub fn set_labels(&mut self, xlab: &str, ylab: &str, tlab: &str) {
        if !xlab.is_empty() {
            self.xlab = xlab.to_string();
        }
        if !ylab.is_empty() {
            self.ylab = ylab.to_string();
        }
        if !tlab.is_empty() {
            self.tlab = tlab.to_string();
        }
    }

    /// `PGLAB` 的绘制部分：等价 `PGMTXT('T',2.0,.5,.5,TOPL)` 等三条。
    pub fn draw_labels(&mut self) {
        let (xl, yl, tl) = (self.xlab.clone(), self.ylab.clone(), self.tlab.clone());
        self.buffer_on();
        if !tl.trim().is_empty() {
            self.mtxt("T", 2.0, 0.5, 0.5, &tl);
        }
        if !xl.trim().is_empty() {
            self.mtxt("B", 3.2, 0.5, 0.5, &xl);
        }
        if !yl.trim().is_empty() {
            self.mtxt("L", 2.2, 0.5, 0.5, &yl);
        }
        self.buffer_off();
    }

    /// `PGMTXT`：在视口边上放置文本。
    pub fn mtxt(&mut self, side: &str, disp: f32, coord: f32, just: f32, text: &str) {
        self.flush_for_text();
        let saved = self.st.attrs.clip;
        self.st.attrs.clip = false;
        {
            let mut p = axes::Painter {
                st: &self.st,
                out: &mut self.list,
            };
            p.mtxt(side, disp, coord, just, text);
        }
        self.st.attrs.clip = saved;
        self.last_clip = None;
        self.emit_clip();
    }

    /// `PGTXT`：在视口内以分数坐标放置文本。
    pub fn txt(&mut self, x: f32, y: f32, angle: f32, just: f32, text: &str) {
        let g = &self.st.geom;
        self.text_dc(g.xoff + x * g.xlen, g.yoff + y * g.ylen, angle, just, text);
    }

    /// `PGPTXT`：在世界坐标放置文本。
    pub fn ptxt(&mut self, x: f64, y: f64, angle: f32, just: f32, text: &str) {
        self.text_wc(x, y, angle, just, text);
    }

    /// `PGTEXT`：在世界坐标 `(x, y)` 写文本，无旋转、居中放置。
    ///
    /// 等价于 `PGPTXT(X, Y, 0.0, 0.0, TEXT)`（同原版 `pgtext.f`）。
    pub fn text(&mut self, x: f64, y: f64, s: &str) {
        self.ptxt(x, y, 0.0, 0.0, s);
    }

    /// `PGETXT`：把交互输入的文本回显到图形屏（对应 `GRETXT`）。
    ///
    /// 原版仅对能把键盘输入直接混排上屏的交互设备有意义；本库的驱动
    /// 从不混排键盘输入，因此按原版语义为空操作。
    pub fn etxt(&mut self) {}

    /// `PGNOTE`：在屏幕固定位置画一行注释（x 为 0..1，y 为行号自顶向下）。
    pub fn note(&mut self, x: f32, y: f32, text: &str) {
        let g = &self.st.geom;
        let dx = g.xoff + x * g.xlen;
        let dy = g.yoff + g.ylen - (1.0 + y) * self.st.ysp();
        self.text_dc(dx, dy, 0.0, 0.0, text);
    }

    /// 文本绘制前打断当前折线。
    fn flush_for_text(&mut self) {
        self.flush_line();
    }

    /// 视口/窗口变化后重置裁剪状态缓存。
    pub(crate) fn reset_clip(&mut self) {
        self.last_clip = None;
        self.emit_clip();
    }
}

/// `PGENV` 的 AXIS → (XOPTS, YOPTS)（'static，供 `PGBOX` 使用）。
///
/// 未知值返回 `("?", "?")`，由调用方发出警告后按 `BCNST` 处理。
fn axis_opt_strings(axis: i32) -> (&'static str, &'static str) {
    match axis {
        -2 => (" ", " "),
        -1 => ("BC", "BC"),
        0 => ("BCNST", "BCNST"),
        1 => ("ABCNST", "ABCNST"),
        2 => ("ABCGNST", "ABCGNST"),
        10 => ("BCNSTL", "BCNST"),
        20 => ("BCNST", "BCNSTL"),
        30 => ("BCNSTL", "BCNSTL"),
        _ => ("?", "?"),
    }
}

/// 打开设备时的版本横幅。对应原版 `PGOPEN` 中驱动 `GROPEN` 输出的
/// `PGPLOT version ...` 行；`PGQINF('VERSION')` 使用同一组常量。
///
/// 输出到 stderr（与原版一致），以免重定向图形输出时污染数据流。
pub fn pgopen_version<D: Driver>(drv: &D) {
    let (w, h) = drv.page_size();
    let (xpin, ypin) = drv.dpi();
    eprintln!(
        "PGPLOT ver{} (pgplot-rs {}): {} {}x{} pixels, {}x{} pixels/inch",
        crate::inquire::PGPLOT_COMPAT,
        crate::inquire::LIB_VERSION,
        drv.name(),
        w,
        h,
        xpin,
        ypin
    );
}

/// `PGBEG`/`PGOPEN` 的环境开关：未设置、或不为 `"FALSE"`/`"0"` 时取默认值。
///
/// 对应原版的 `NO Cousins`、`CALS`、`PGQEDIT`、`Dumb Terminal` 四项。
pub fn env_flag(name: &str, default: bool) -> bool {
    match var(name) {
        Ok(v) => {
            let u = v.trim().to_uppercase();
            if u == "FALSE" || u == "0" || u == "NO" {
                false
            } else if u == "TRUE" || u == "1" || u == "YES" {
                true
            } else {
                default
            }
        }
        Err(_) => default,
    }
}

/// 原版的四个环境开关名（供上层与测试引用）。
pub const NO_COUSINS: &str = "NO Cousins";
/// Fortran 预处理器风格坐标轴标注
pub const CALS: &str = "CALS";
/// `PGCURS` 接受键盘编辑
pub const PGQEDIT: &str = "PGQEDIT";
/// 禁用终端控制序列
pub const DUMB_TERMINAL: &str = "Dumb Terminal";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::PlotDevice;
    use crate::driver::{Caps, DevError, Prim, RenderCtx};
    use std::cell::Cell;

    #[derive(Default)]
    struct Rec {
        prims: Vec<Prim>,
        pages: Cell<u32>,
    }

    impl Driver for Rec {
        fn name(&self) -> &str {
            "REC"
        }
        fn caps(&self) -> Caps {
            Caps {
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
        fn begin_page(&mut self) -> Result<(), DevError> {
            self.pages.set(self.pages.get() + 1);
            Ok(())
        }
        fn submit(&mut self, prims: &[Prim], _c: &RenderCtx<'_>) {
            self.prims.extend_from_slice(prims);
        }
    }

    fn dev() -> PlotDevice<Rec> {
        let mut d = PlotDevice::new(Rec::default());
        d.open().unwrap();
        d
    }

    /// 首条描边图元的最高点（像素 y 向下，故取最小 y）。
    fn first_stroke_top(prims: &[Prim]) -> Option<f32> {
        prims.iter().find_map(top_of)
    }

    /// 末条描边图元的最高点。
    fn last_stroke_top(prims: &[Prim]) -> Option<f32> {
        prims.iter().rev().find_map(top_of)
    }

    fn top_of(p: &Prim) -> Option<f32> {
        if let Prim::Stroke { pts, .. } = p {
            pts.iter().map(|q| q.y).fold(None, |acc: Option<f32>, v| {
                Some(acc.map_or(v, |a| a.min(v)))
            })
        } else {
            None
        }
    }

    #[test]
    fn vsiz_sets_viewport_in_pixels() {
        let mut d = dev();
        assert_eq!(d.vsiz(1.0, 5.0, 0.5, 3.5), SetWin::Ok);
        let (x, y, w, h) = d.viewport_dc();
        assert_eq!((x, y, w, h), (100.0, 50.0, 400.0, 300.0));
        assert_eq!(d.qvsz(), (1.0, 5.0, 0.5, 3.5));
    }

    #[test]
    fn vsiz_rejects_inverted() {
        let mut d = dev();
        assert!(matches!(d.vsiz(5.0, 1.0, 0.0, 1.0), SetWin::Invalid(_)));
    }

    #[test]
    fn vstd_leaves_four_char_margins() {
        let mut d = dev();
        d.sch(1.0);
        d.vstd();
        let r = 4.0 * d.st.ysp();
        let (x, y, w, h) = d.viewport_dc();
        assert!((x - r).abs() < 1e-3, "x={x} r={r}");
        assert!((y - r).abs() < 1e-3);
        assert!((w - (800.0 - 2.0 * r)).abs() < 1e-2);
        assert!((h - (600.0 - 2.0 * r)).abs() < 1e-2);
    }

    #[test]
    fn vpas_and_svp_are_normalized() {
        let mut d = dev();
        d.vpas(0.25, 0.75, 0.0, 1.0);
        let (x, y, w, h) = d.viewport_dc();
        assert_eq!((x, w), (200.0, 400.0));
        assert_eq!((y, h), (0.0, 600.0));
        // PGSUBP 把当前面板置为最后一个（下一次 PGPAGE 会换页）
        d.subp(2, 2);
        assert_eq!(d.qpanel(), (2, 2, 2, 2));
        d.svp(0.0, 1.0, 0.0, 1.0);
        let (x, y, w, h) = d.viewport_dc();
        assert_eq!((w, h), (400.0, 300.0));
        assert_eq!((x, y), (400.0, 0.0), "面板 (2,2) 位于右下");
    }

    #[test]
    fn swin_updates_transform() {
        let mut d = dev();
        d.vsiz(1.0, 5.0, 0.5, 3.5);
        assert_eq!(d.swin(0.0, 10.0, -5.0, 5.0), SetWin::Ok);
        assert_eq!(d.qwin(), (0.0, 10.0, -5.0, 5.0));
        assert_eq!(d.st.scale.xscl, 40.0);
        assert_eq!(d.st.scale.yscl, 30.0);
        assert!(matches!(d.swin(1.0, 1.0, 0.0, 1.0), SetWin::Invalid(_)));
    }

    #[test]
    fn wnad_makes_scales_equal_and_centers() {
        let mut d = dev();
        d.vsiz(0.0, 8.0, 0.0, 6.0);
        d.wnad(0.0, 10.0, 0.0, 10.0);
        // 世界范围相同、视口 8x6 英寸 → scale = 6/10 = 0.6 单位/英寸
        let xs = (d.st.scale.xscl as f64) / d.st.geom.xpin as f64;
        let ys = (d.st.scale.yscl as f64) / d.st.geom.ypin as f64;
        assert!((xs - ys).abs() < 1e-5, "xs={xs} ys={ys}");
        // 视口在 x 方向收缩并居中：scale = min(800/100/10, 600/100/10) = 0.6 单位/英寸
        let (x, _y, w, h) = d.viewport_dc();
        assert_eq!((w, h), (600.0, 600.0));
        assert_eq!(x, (800.0 - 600.0) / 2.0);
    }

    #[test]
    fn env_pages_and_boxes() {
        let mut d = dev();
        let before = d.drv.pages.get();
        d.env(0.0, 10.0, 0.0, 100.0, 0, 0);
        // 首次 env 不应产生空白页翻页，内容落在 open() 的第 1 页
        assert_eq!(d.drv.pages.get(), before);
        assert_eq!(d.qwin(), (0.0, 10.0, 0.0, 100.0));
        // 视口为标准视口
        let r = 4.0 * d.st.ysp();
        let (x, _, w, _) = d.viewport_dc();
        assert!((x - r).abs() < 1e-3);
        assert!((w - (800.0 - 2.0 * r)).abs() < 1e-2);
        d.update().unwrap();
        assert!(d.drv.prims.iter().any(|p| matches!(p, Prim::Stroke { .. })));
    }

    #[test]
    fn env_just_equal_scales_viewport() {
        let mut d = dev();
        d.env(0.0, 10.0, 0.0, 10.0, 1, 0);
        // 等比例：较窄的方向收缩
        let (w, h) = (d.st.geom.xlen, d.st.geom.ylen);
        let (xs, ys) = (d.st.scale.xscl, d.st.scale.yscl);
        assert!(
            (xs / d.st.geom.xpin - ys / d.st.geom.ypin).abs() < 1e-4,
            "{w}x{h}"
        );
    }

    #[test]
    fn env_auto_uses_accumulated_extent() {
        let mut d = dev();
        d.note_data(&[0.0, 10.0], &[0.0, 20.0]);
        d.env_auto(0, 0);
        let (x0, x1, y0, y1) = d.qwin();
        assert!(x0 < 0.0 && x1 > 10.0, "{x0}..{x1}");
        assert!(y0 < 0.0 && y1 > 20.0, "{y0}..{y1}");
    }

    #[test]
    fn env_rejects_equal_limits() {
        let mut d = dev();
        d.swin(1.0, 2.0, 3.0, 4.0);
        d.env(0.0, 0.0, 0.0, 1.0, 0, 0);
        assert_eq!(d.qwin(), (1.0, 2.0, 3.0, 4.0), "非法范围不得改变窗口");
    }

    #[test]
    fn env_illegal_axis_falls_back() {
        let mut d = dev();
        d.env(0.0, 1.0, 0.0, 1.0, 0, 7);
        assert_eq!(d.qwin(), (0.0, 1.0, 0.0, 1.0));
        // 仍应画出默认框
        d.update().unwrap();
        assert!(d.drv.prims.iter().any(|p| matches!(p, Prim::Stroke { .. })));
    }

    #[test]
    fn subp_and_panel_navigation() {
        let mut d = dev();
        assert_eq!(d.subp(2, 3), (2, 3));
        assert_eq!(d.qsub(), (2, 3));
        assert_eq!(d.qpanel(), (2, 3, 2, 3), "PGSUBP 后位于最后面板");
        d.pani(2, 1);
        assert_eq!(d.qpanel(), (2, 1, 2, 3));
        let (x, y, _, _) = d.viewport_dc();
        assert_eq!(x, 400.0);
        assert_eq!(y, 400.0);
        // 行优先推进：(2,1) -> 换行 (1,2)
        d.advance();
        assert_eq!(d.qpanel(), (1, 2, 2, 3));
        d.advance();
        assert_eq!(d.qpanel(), (2, 2, 2, 3));
    }

    #[test]
    fn advance_wraps_to_new_page() {
        let mut d = dev();
        d.subp(1, 1);
        d.pani(1, 1);
        // 先画内容，使 content_emitted=true，这样 wrap 时才会触发驱动翻页
        d.line(&[0.0, 1.0], &[0.0, 1.0], false);
        d.update().unwrap();
        let p = d.drv.pages.get();
        d.advance();
        assert_eq!(d.drv.pages.get(), p + 1);
        assert_eq!(d.qpanel(), (1, 1, 1, 1));
    }

    #[test]
    fn subp_sign_selects_panel_order() {
        let mut d = dev();
        // PGSUBP(-2,2) → 列优先
        d.subp(-2, 2);
        assert!(!d.st.geom.row_order);
        d.pani(1, 1);
        d.advance();
        assert_eq!(d.qpanel(), (1, 2, 2, 2));
        d.advance();
        assert_eq!(d.qpanel(), (2, 1, 2, 2));
        // PGSUBP(2,2) → 行优先
        d.subp(2, 2);
        assert!(d.st.geom.row_order);
    }

    #[test]
    fn pap_resizes_view_surface() {
        let mut d = dev();
        // 800x600 @ 100dpi = 8x6 英寸；PGPAP(4, 0.5) → 4x2 英寸 = 400x200 px
        assert_eq!(d.pap(4.0, 0.5), SetWin::Ok);
        assert!(d.st.panel_fixed);
        assert_eq!(d.view_surface(), (4.0, 2.0));
        assert_eq!((d.st.geom.page_w, d.st.geom.page_h), (400.0, 200.0));
        // 单面板时面板尺寸 == 视图表面（英寸）
        assert_eq!(d.qpap(), (4.0, 2.0));
        // 非法参数
        assert!(matches!(d.pap(-1.0, 0.5), SetWin::Invalid(_)));
        assert!(matches!(d.pap(4.0, 0.0), SetWin::Invalid(_)));
    }

    #[test]
    fn pap_zero_width_uses_largest_fitting() {
        let mut d = dev();
        d.pap(0.0, 2.0);
        // 6/8 = 0.75 < 2 → 高度为上限：page 6 英寸高 → 宽 3 英寸
        let (w, h) = d.view_surface();
        assert!((h - 6.0).abs() < 1e-4, "{w}x{h}");
        assert!((w - 3.0).abs() < 1e-4);
    }

    #[test]
    fn labels_and_mtxt() {
        let mut d = dev();
        d.set_labels("Time", "Flux", "NGC 1234");
        assert_eq!(d.xlab, "Time");
        assert_eq!(d.ylab, "Flux");
        assert_eq!(d.tlab, "NGC 1234");
        d.vsiz(0.0, 8.0, 0.0, 6.0);
        d.sch(1.0);
        let n = d.drv.prims.len();
        d.draw_labels();
        d.update().unwrap();
        assert!(d.drv.prims.len() > n, "三条标签应产生图元");
        d.mtxt("B", 1.2, 0.5, 0.5, "hello");
        d.update().unwrap();
        assert!(d.drv.prims.iter().any(|p| matches!(p, Prim::Stroke { .. })));
        // 空标签不改变已有设置
        d.set_labels("", "", "");
        assert_eq!(d.xlab, "Time");
    }

    #[test]
    fn txt_and_ptxt_positions() {
        let mut d = dev();
        d.vsiz(1.0, 5.0, 1.0, 4.0);
        d.sch(1.0);
        let n = d.drv.prims.len();
        d.txt(0.0, 0.0, 0.0, 0.0, "A");
        d.update().unwrap();
        let xs: Vec<f32> = d.drv.prims[n..]
            .iter()
            .filter_map(|p| {
                if let Prim::Stroke { pts, .. } = p {
                    pts.iter().map(|q| q.x).reduce(f32::min)
                } else {
                    None
                }
            })
            .collect();
        assert!(xs.iter().all(|v| *v >= 100.0 - 1.0), "应落在视口内: {xs:?}");
        d.swin(0.0, 10.0, 0.0, 10.0);
        d.ptxt(5.0, 5.0, 0.0, 0.5, "B");
        d.update().unwrap();
    }

    #[test]
    fn note_draws_top_down_rows() {
        let mut d = dev();
        d.vsiz(0.0, 8.0, 0.0, 6.0);
        d.sch(1.0);
        d.note(0.0, 0.0, "line 0");
        d.update().unwrap();
        let y0 = first_stroke_top(&d.drv.prims).expect("第一行应有笔画");
        d.note(0.0, 1.0, "line 1");
        d.update().unwrap();
        let y1 = last_stroke_top(&d.drv.prims).expect("第二行应有笔画");
        assert!(y1 > y0 + 1.0, "像素 y 向下，第二行更靠下: {y0} {y1}");
    }

    #[test]
    fn viewport_change_resets_clip_prim() {
        let mut d = dev();
        let n = d.list.len();
        d.vsiz(1.0, 5.0, 1.0, 4.0);
        assert!(d.list[n..]
            .iter()
            .any(|p| matches!(p, Prim::Clip { rect: Some(_) })));
    }

    #[test]
    fn axis_opt_strings_cover_all_legal_values() {
        assert_eq!(axis_opt_strings(-2), (" ", " "));
        assert_eq!(axis_opt_strings(-1), ("BC", "BC"));
        assert_eq!(axis_opt_strings(0), ("BCNST", "BCNST"));
        assert_eq!(axis_opt_strings(1), ("ABCNST", "ABCNST"));
        assert_eq!(axis_opt_strings(2), ("ABCGNST", "ABCGNST"));
        assert_eq!(axis_opt_strings(10), ("BCNSTL", "BCNST"));
        assert_eq!(axis_opt_strings(20), ("BCNST", "BCNSTL"));
        assert_eq!(axis_opt_strings(30), ("BCNSTL", "BCNSTL"));
        assert_eq!(axis_opt_strings(3), ("?", "?"));
    }

    #[test]
    fn env_flag_reads_tri_state() {
        // 未设置 → 默认值
        assert!(env_flag("PGPL_NOT_SET_XYZ", true));
        assert!(!env_flag("PGPL_NOT_SET_XYZ", false));
        std::env::set_var("PGPL_TEST_FLAG", " false ");
        assert!(!env_flag("PGPL_TEST_FLAG", true));
        std::env::set_var("PGPL_TEST_FLAG", "YES");
        assert!(env_flag("PGPL_TEST_FLAG", false));
        std::env::set_var("PGPL_TEST_FLAG", "maybe");
        assert!(env_flag("PGPL_TEST_FLAG", true), "无法识别时保留默认");
        std::env::remove_var("PGPL_TEST_FLAG");
    }

    #[test]
    fn pgopen_version_prints_banner() {
        let d = dev();
        // 仅验证可调用且不 panic（横幅写 stderr，此处不捕获）
        pgopen_version(&d.drv);
    }

    #[test]
    fn version_strings_are_consistent() {
        // 横幅与 PGQINF 必须报同一版本
        assert!(crate::inquire::VERSION.starts_with(&format!("v{}", crate::inquire::PGPLOT_COMPAT)));
        assert!(!crate::inquire::LIB_VERSION.is_empty());
        assert_eq!(NO_COUSINS, "NO Cousins");
        assert_eq!(DUMB_TERMINAL, "Dumb Terminal");
        assert_eq!(CALS, "CALS");
        assert_eq!(PGQEDIT, "PGQEDIT");
    }
}
