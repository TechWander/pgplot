//! 设备状态：页面/面板/视口/窗口几何 + 绘图属性 + 坐标变换。
//!
//! 对应原版 `pgplot.inc`（PGPLT1）与 `grpckg1.inc`（GRCM00）两个公共块，
//! 但合并为单一结构，避免 Fortran 全局状态带来的可重入性问题。
//!
//! # 坐标空间
//!
//! | 名称 | 约定 |
//! |---|---|
//! | 世界坐标 (WC) | 用户数据坐标，可为负向/对数 |
//! | 设备坐标 (DC) | **像素**，原点在页面左下角，y 向上（同原版） |
//! | 像素坐标 (PX) | **像素**，原点在页面左上角，y 向下（帧缓冲约定） |
//!
//! 内核在变换的最后一步完成 `py = page_h - ydc` 翻转，因此显示列表里
//! 全部是 PX，光栅后端可直接消费。

use pgpl_core::geom::Pt;

use crate::driver::{FillStyle, LineStyle};

/// 页面几何：视图表面尺寸、面板划分、视口位置。
#[derive(Clone, Debug)]
pub struct Geom {
    /// 页面宽（像素）
    pub page_w: f32,
    /// 页面高（像素）
    pub page_h: f32,
    /// 每英寸像素数 x
    pub xpin: f32,
    /// 每英寸像素数 y
    pub ypin: f32,
    /// 面板列数
    pub nx: i32,
    /// 面板行数
    pub ny: i32,
    /// 当前面板列号（1-based）
    pub nxc: i32,
    /// 当前面板行号（1-based，自下而上）
    pub nyc: i32,
    /// 面板宽（像素）
    pub panel_w: f32,
    /// 面板高（像素）
    pub panel_h: f32,
    /// 面板按行优先排布（true）还是列优先
    pub row_order: bool,
    /// 视口左边（相对面板原点，像素）
    pub xvp: f32,
    /// 视口底边（相对面板原点，像素）
    pub yvp: f32,
    /// 视口宽（像素）
    pub xlen: f32,
    /// 视口高（像素）
    pub ylen: f32,
    /// 视口左下角 x（页面 DC 像素）
    pub xoff: f32,
    /// 视口左下角 y（页面 DC 像素）
    pub yoff: f32,
}

impl Geom {
    /// 以像素尺寸与 dpi 构造，默认单面板、满页视口。
    pub fn new(w: u32, h: u32, xpin: f32, ypin: f32) -> Geom {
        let (wf, hf) = (w as f32, h as f32);
        let mut g = Geom {
            page_w: wf,
            page_h: hf,
            xpin,
            ypin,
            nx: 1,
            ny: 1,
            nxc: 1,
            nyc: 1,
            panel_w: wf,
            panel_h: hf,
            row_order: true,
            xvp: 0.0,
            yvp: 0.0,
            xlen: wf,
            ylen: hf,
            xoff: 0.0,
            yoff: 0.0,
        };
        g.recalc_panel();
        g
    }

    /// 重新计算面板尺寸（`PGSUBP` 改变 nx/ny 后调用）。
    pub fn recalc_panel(&mut self) {
        self.panel_w = self.page_w / self.nx.max(1) as f32;
        self.panel_h = self.page_h / self.ny.max(1) as f32;
    }

    /// 由视口（相对面板，像素）推导页面偏移，对应 PGVSIZ 的 PGXOFF/PGYOFF。
    pub fn set_viewport(&mut self, xvp: f32, yvp: f32, xlen: f32, ylen: f32) {
        self.xvp = xvp;
        self.yvp = yvp;
        self.xlen = xlen;
        self.ylen = ylen;
        self.recalc_offsets();
    }

    /// 面板序号变化后重算偏移（对应 PGVSIZ/PGPANI 中的 PGXOFF/PGYOFF 公式）。
    pub fn recalc_offsets(&mut self) {
        self.xoff = self.xvp + (self.nxc - 1) as f32 * self.panel_w;
        self.yoff = self.yvp + (self.ny - self.nyc) as f32 * self.panel_h;
    }

    /// 视口矩形（DC，左下 + 尺寸）。
    pub fn vp_rect(&self) -> (f32, f32, f32, f32) {
        (self.xoff, self.yoff, self.xlen, self.ylen)
    }

    /// 面板短边（设备像素），对应 `PGSCH` 里的
    /// `min(PGXSZ*PGYPIN/PGXPIN, PGYSZ)`。字符高度以此为基准。
    pub fn short_side(&self) -> f32 {
        if self.panel_w / self.xpin > self.panel_h / self.ypin {
            self.panel_h
        } else {
            self.panel_w * self.ypin / self.xpin
        }
    }
}

/// 世界窗口（`PGXBLC..PGYTRC`）与标度方式。
#[derive(Clone, Copy, Debug)]
pub struct Win {
    /// 视口左下角对应的世界 x
    pub xblc: f32,
    /// 视口右上角对应的世界 x
    pub xtrc: f32,
    /// 视口左下角对应的世界 y
    pub yblc: f32,
    /// 视口右上角对应的世界 y
    pub ytrc: f32,
    /// x 轴按对数标注（世界坐标即 log10 值）
    pub xlog: bool,
    /// y 轴按对数标注
    pub ylog: bool,
}

impl Default for Win {
    fn default() -> Win {
        Win {
            xblc: 0.0,
            xtrc: 1.0,
            yblc: 0.0,
            ytrc: 1.0,
            xlog: false,
            ylog: false,
        }
    }
}

/// 世界→DC 的仿射系数（对应 PGXORG/PGXSCL 等）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Scale {
    /// 世界 x=0 对应的 DC x
    pub xorg: f32,
    /// 世界 y=0 对应的 DC y
    pub yorg: f32,
    /// DC 像素 / 世界 x 单位
    pub xscl: f32,
    /// DC 像素 / 世界 y 单位
    pub yscl: f32,
}

/// 绘图属性（合并 GR 层与 PG 层的样式量）。
#[derive(Clone, Copy, Debug)]
pub struct Attrs {
    /// 当前颜色索引
    pub ci: u16,
    /// 线宽（像素，PGPLOT 约定 0 => 1）
    pub lwidth: f32,
    /// 线型码 1..5（GR 层 `GRSTYL`）；图案由 [`State::line_style`] 现算，
    /// 以免页面尺寸变化后留下过期的像素长度
    pub lsty: i32,
    /// marker 符号号（语义同 GRMARK：>127 直接为 Hershey 号，0..127 查表，<0 画多边形）
    pub mark: i32,
    /// 大写字符高度（像素）
    pub char_h: f32,
    /// `PGCHAS`：最近一次 `PGSCH` 传入的倍数（`PGQCH` 的返回值）
    pub char_size: f32,
    /// 字体 1..4
    pub font: u8,
    /// 字符宽高比
    pub chratio: f32,
    /// 填充样式（GR 层 `GRFAS`，1..5；驱动落地时使用）
    pub fill: FillStyle,
    /// `PGFAS`：填充区样式码 1..4（`PGSFS`/`PGQFS`），
    /// 决定 `PGPOLY`/`PGRECT`/`PGCIRC` 的画法
    pub fas: i32,
    /// 是否裁剪到视口
    pub clip: bool,
    /// 箭头张角（度，`PGSAH` 的 AHANG）
    pub arrow_angle: f32,
    /// 箭头倒钩分数（`PGSAH` 的 AHBARB；0=实心尖头，1=仅留杆）
    pub arrow_vent: f32,
    /// 箭头填充样式（`PGSAH` 的 AHFS）
    pub arrow_fill: FillStyle,
    /// 文本背景色索引（0 = 透明）
    pub text_bg: u16,
    /// 阴影线 (角度 deg, 间距/字符高, 相位/字符高)
    pub hatch: (f32, f32, f32),
}

impl Default for Attrs {
    fn default() -> Attrs {
        Attrs {
            ci: 1,
            lwidth: 1.0,
            lsty: 1,
            mark: 1,
            char_h: 8.4,
            char_size: 1.0,
            font: 1,
            chratio: 1.0,
            fill: FillStyle::Solid,
            fas: 1,
            clip: true,
            arrow_angle: 45.0,
            arrow_vent: 0.3,
            arrow_fill: FillStyle::Solid,
            text_bg: 0,
            hatch: (45.0, 1.0, 0.0),
        }
    }
}

/// 完整设备状态。
#[derive(Clone, Debug)]
pub struct State {
    /// 几何
    pub geom: Geom,
    /// 世界窗口
    pub win: Win,
    /// 派生标度
    pub scale: Scale,
    /// 属性
    pub attrs: Attrs,
    /// 当前笔位置（DC 像素，y 向上）
    pub pen: Pt,
    /// 颜色索引可用范围（对应 GRMNCI/GRMXCI）
    pub ci_range: (i16, i16),
    /// 灰度/图像传递函数类型（0=线性, 1=对数, 2=平方根；对应 `PGITF`）
    pub transfer: i32,
    /// 是否已调用过 PGPAP（对应 GRADJU/PGPFIX）
    pub panel_fixed: bool,
    /// 数据范围累积（用于 PGENV 自动缩放）：(x0,x1,y0,y1)
    pub extent: Option<(f64, f64, f64, f64)>,
    /// 已经发出的告警文本。原版 `GRWARN` 只写 stderr；这里额外留档，
    /// 便于测试断言与 FFI 层查询（`PGERRO` 语义不等价，故不对其暴露）。
    pub warns: std::cell::RefCell<Vec<String>>,
}

impl State {
    /// 以驱动给出的页面几何构造初始状态。
    pub fn new(geom: Geom) -> State {
        let mut s = State {
            geom,
            win: Win::default(),
            scale: Scale::default(),
            attrs: Attrs::default(),
            pen: Pt::new(0.0, 0.0),
            ci_range: (1, 32),
            transfer: 0,
            panel_fixed: false,
            extent: None,
            warns: std::cell::RefCell::new(Vec::new()),
        };
        s.attrs.char_h = s.char_h_from_scale(s.geom.short_side() / 520.0);
        s.recalc_scale();
        s
    }

    /// 字符高度（像素）与 GRCSCL 的换算：PGPLOT 中大写高 = 21 网格单位，
    /// 而 `FACTOR = GRCSCL/2.5`，故 `cap = 21*GRCSCL/2.5 = 8.4*GRCSCL`。
    pub fn char_h_from_scale(&self, grcscl: f32) -> f32 {
        8.4 * grcscl
    }

    /// 由字符高度反推 GRCSCL。
    pub fn grcscl(&self) -> f32 {
        self.attrs.char_h / 8.4
    }

    /// 当前线型图案（对应 GR 层 `GRDASH`/`GRPATN`）。
    ///
    /// 图案长度按绘图表面高（`GRYMXA` = [`Geom::page_h`]）折算，与原版
    /// `GRSLS` 一致；因此改变页面尺寸后无需重设线型。
    pub fn line_style(&self) -> LineStyle {
        LineStyle::from_code(self.attrs.lsty, self.geom.page_h)
    }

    /// 字符 x 间距（像素）：`XSPACE = 10*GRCSCL`。
    pub fn xsp(&self) -> f32 {
        10.0 * self.grcscl()
    }

    /// 字符 y 间距（像素）：`YSPACE = 13*GRCSCL`。
    pub fn ysp(&self) -> f32 {
        13.0 * self.grcscl()
    }

    /// 依据当前视口与窗口重算 `PGXORG/PGXSCL`（对应内部例程 PGVW）。
    pub fn recalc_scale(&mut self) {
        let g = &self.geom;
        let w = &self.win;
        let dx = (w.xtrc - w.xblc).abs();
        let dy = (w.ytrc - w.yblc).abs();
        self.scale.xscl = if dx > 0.0 { g.xlen / dx } else { 0.0 };
        self.scale.yscl = if dy > 0.0 { g.ylen / dy } else { 0.0 };
        if w.xblc > w.xtrc {
            self.scale.xscl = -self.scale.xscl;
        }
        if w.yblc > w.ytrc {
            self.scale.yscl = -self.scale.yscl;
        }
        self.scale.xorg = g.xoff - w.xblc * self.scale.xscl;
        self.scale.yorg = g.yoff - w.yblc * self.scale.yscl;
    }

    /// 世界 → DC（y 向上）。
    pub fn wc_to_dc(&self, x: f64, y: f64) -> Pt {
        Pt::new(
            self.scale.xorg + x as f32 * self.scale.xscl,
            self.scale.yorg + y as f32 * self.scale.yscl,
        )
    }

    /// 世界 → 像素（y 向下）。
    pub fn wc_to_px(&self, x: f64, y: f64) -> Pt {
        let d = self.wc_to_dc(x, y);
        Pt::new(d.x, self.geom.page_h - d.y)
    }

    /// DC → 像素。
    pub fn dc_to_px(&self, p: Pt) -> Pt {
        Pt::new(p.x, self.geom.page_h - p.y)
    }

    /// 像素 → DC。
    pub fn px_to_dc(&self, p: Pt) -> Pt {
        Pt::new(p.x, self.geom.page_h - p.y)
    }

    /// 像素 → 世界（用于游标与 `PGQPOS`）。
    pub fn px_to_wc(&self, p: Pt) -> (f64, f64) {
        let d = self.px_to_dc(p);
        self.dc_to_wc(d)
    }

    /// DC → 世界。
    pub fn dc_to_wc(&self, d: Pt) -> (f64, f64) {
        let x = if self.scale.xscl != 0.0 {
            (d.x - self.scale.xorg) as f64 / self.scale.xscl as f64
        } else {
            0.0
        };
        let y = if self.scale.yscl != 0.0 {
            (d.y - self.scale.yorg) as f64 / self.scale.yscl as f64
        } else {
            0.0
        };
        (x, y)
    }

    /// 视口矩形（像素，y 向下，左上→右下）。
    pub fn vp_rect_px(&self) -> (f32, f32, f32, f32) {
        let y0 = self.geom.page_h - (self.geom.yoff + self.geom.ylen);
        (
            self.geom.xoff,
            y0,
            self.geom.xoff + self.geom.xlen,
            y0 + self.geom.ylen,
        )
    }

    /// 世界坐标是否落在当前视口内（宽松判定，用于 extent 累积）。
    pub fn in_window(&self, x: f64, y: f64) -> bool {
        let (lo, hi) = order2(self.win.xblc, self.win.xtrc);
        let (lo2, hi2) = order2(self.win.yblc, self.win.ytrc);
        x >= lo as f64 && x <= hi as f64 && y >= lo2 as f64 && y <= hi2 as f64
    }

    /// 累积数据范围（供 `PGENV` 自动缩放与 `PGQAHS` 查询）。
    pub fn note_extent(&mut self, x: f64, y: f64) {
        self.extent = Some(match self.extent {
            None => (x, x, y, y),
            Some((x0, x1, y0, y1)) => (x0.min(x), x1.max(x), y0.min(y), y1.max(y)),
        });
    }
}

/// 返回升序排列的两个值。
pub fn order2(a: f32, b: f32) -> (f32, f32) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st() -> State {
        let mut g = Geom::new(800, 600, 100.0, 100.0);
        g.set_viewport(100.0, 50.0, 600.0, 500.0);
        let mut s = State::new(g);
        s.win = Win {
            xblc: 0.0,
            xtrc: 10.0,
            yblc: -5.0,
            ytrc: 5.0,
            xlog: false,
            ylog: false,
        };
        s.recalc_scale();
        s
    }

    #[test]
    fn scale_matches_pgvw_formula() {
        let s = st();
        // xscl = xlen/|xtrc-xblc| = 600/10
        assert_eq!(s.scale.xscl, 60.0);
        assert_eq!(s.scale.yscl, 50.0);
        // xorg = xoff - xblc*xscl = 100
        assert_eq!(s.scale.xorg, 100.0);
        assert_eq!(s.scale.yorg, 50.0 - (-5.0) * 50.0,);
    }

    #[test]
    fn window_corners_map_to_viewport_corners() {
        let s = st();
        let bl = s.wc_to_dc(0.0, -5.0);
        let tr = s.wc_to_dc(10.0, 5.0);
        assert_eq!((bl.x, bl.y), (100.0, 50.0));
        assert_eq!((tr.x, tr.y), (700.0, 550.0));
        // 像素坐标翻转 y：DC y=550 → px y=600-550=50
        let p = s.wc_to_px(10.0, 5.0);
        assert_eq!((p.x, p.y), (700.0, 50.0));
    }

    #[test]
    fn inverted_axis_flips_scale() {
        let mut s = st();
        s.win.xblc = 10.0;
        s.win.xtrc = 0.0;
        s.recalc_scale();
        assert!(s.scale.xscl < 0.0);
        let a = s.wc_to_dc(0.0, 0.0);
        let b = s.wc_to_dc(10.0, 0.0);
        assert!(a.x > b.x, "反向窗口应使 x 递减");
    }

    #[test]
    fn roundtrip_world_pixel() {
        let s = st();
        for (x, y) in [(0.0, -5.0), (3.25, 1.5), (10.0, 5.0)] {
            let p = s.wc_to_px(x, y);
            let (rx, ry) = s.px_to_wc(p);
            assert!(
                (rx - x).abs() < 1e-4 && (ry - y).abs() < 1e-4,
                "({x},{y}) -> {rx},{ry}"
            );
        }
    }

    #[test]
    fn panel_offsets_follow_pgvsiz_formula() {
        let mut g = Geom::new(800, 600, 100.0, 100.0);
        g.nx = 2;
        g.ny = 3;
        g.recalc_panel();
        assert_eq!((g.panel_w, g.panel_h), (400.0, 200.0));
        g.nxc = 2;
        g.nyc = 1;
        g.set_viewport(10.0, 10.0, 300.0, 150.0);
        // xoff = xvp + (nxc-1)*panel_w = 10+400
        assert_eq!(g.xoff, 410.0);
        // yoff = yvp + (ny-nyc)*panel_h = 10 + 2*200
        assert_eq!(g.yoff, 410.0);
        // 列优先时 nyc 语义不变，只影响 nxc 推进方向（由 API 层负责）
        g.row_order = false;
        g.recalc_offsets();
        assert_eq!(g.xoff, 410.0);
    }

    #[test]
    fn char_scale_conversions() {
        let mut s = st();
        s.attrs.char_h = 16.8; // GRCSCL = 2
        assert_eq!(s.grcscl(), 2.0);
        assert_eq!(s.xsp(), 20.0);
        assert_eq!(s.ysp(), 26.0);
        assert_eq!(s.char_h_from_scale(1.0), 8.4);
    }

    #[test]
    fn extent_accumulates() {
        let mut s = st();
        assert!(s.extent.is_none());
        s.note_extent(1.0, 2.0);
        s.note_extent(-3.0, 5.0);
        assert_eq!(s.extent, Some((-3.0, 1.0, 2.0, 5.0)));
    }

    #[test]
    fn vp_rect_px_flips_y() {
        let s = st();
        let (x0, y0, x1, y1) = s.vp_rect_px();
        assert_eq!((x0, x1), (100.0, 700.0));
        // DC yoff=50, ylen=500 → DC 顶 550 → px 顶 600-550=50
        assert_eq!((y0, y1), (50.0, 550.0));
        assert!(y0 < y1);
    }
}
