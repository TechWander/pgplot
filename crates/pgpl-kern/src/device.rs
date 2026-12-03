//! 设备对象：PGPLOT 状态机主体。
//!
//! [`PlotDevice`] 把 PG* 调用序列翻译成显示列表（[`Prim`]），并在
//! 合适时机提交给后端 [`Driver`]。它对应原版 `pgplot.inc` 的 PG 层，
//! 但每个实例自带状态，因此可重入、可多线程并行开多个设备。

use std::sync::Arc;

use pgpl_core::color::{ColorMap, Rgb};
use pgpl_core::geom::{Pt, Rect};
use pgpl_core::markers::{self, MarkerStyle};
use pgpl_core::text as core_text;

use crate::axes;
use crate::driver::{Caps, DevError, Driver, FillStyle, LineStyle, Prim, RenderCtx};
use crate::state::{Geom, State, Win};

/// 单次 `PGLINE` 最多缓冲的点数（对应原版 NBUF=1000）。
const NBUF: usize = 1000;

/// 一个已打开的绘图设备。
pub struct PlotDevice<D: Driver> {
    /// 设备状态
    pub st: State,
    /// 后端驱动
    pub drv: D,
    /// 颜色表
    pub colors: ColorMap,
    /// 待提交显示列表
    pub(crate) list: Vec<Prim>,
    /// 当前折线累加器
    cur: Vec<Pt>,
    /// 显示列表是否已包含未提交的图元
    pub(crate) dirty: bool,
    /// 当前页是否已有实际绘图内容（排除纯 Clip），用于 `advance()` 避免空页翻页
    pub(crate) content_emitted: bool,
    /// `PGBBUF`/`PGEBUF` 缓冲层数
    buf_level: i32,
    /// 是否已 `PGOPEN`
    open: bool,
    /// 已画过内容、需要提示换页（对应 PGADVS）
    advanced: bool,
    /// `PGSAVE`/`PGUNSA` 属性栈
    pub(crate) saved: Vec<crate::plot::SavedAttrs>,
    /// 完整设备规格串（`PGOPEN` 的参数，对应 `GRQDEV`）
    pub spec: String,
    /// 换页提示开关（`PGASK`/PGPRMP）
    pub prompt: bool,
    /// 设备编号（对应原版 `PGID`，由会话层分配）
    pub pgid: i32,
    /// 页面标题（`PGBEG` 的 LABEL）
    pub label: String,
    /// 用户标识（`PGBEG` 的 USER）
    pub user: String,
    /// x 轴标签（`PGLAB`）
    pub xlab: String,
    /// y 轴标签（`PGLAB`）
    pub ylab: String,
    /// 页面顶部标签（`PGLAB`）
    pub tlab: String,
    /// log 轴标记（`PGLAB`，`"0"` 表示未设置）
    pub loglab: [String; 2],
    /// 上一次的裁剪状态，用于避免重复发 `Prim::Clip`
    pub(crate) last_clip: Option<Option<(f32, f32, f32, f32)>>,
}

impl<D: Driver> PlotDevice<D> {
    /// 用驱动构造设备，但不立即打开（对应 `PGOPEN` 之前的状态）。
    pub fn new(drv: D) -> PlotDevice<D> {
        let (w, h) = drv.page_size();
        let (xpin, ypin) = drv.dpi();
        let geom = Geom::new(w, h, xpin, ypin);
        let st = State::new(geom);
        let caps = drv.caps();
        let mut colors = ColorMap::standard(caps.max_ci as usize + 1);
        if !caps.color {
            colors = ColorMap::monochrome(caps.max_ci as usize + 1);
        }
        PlotDevice {
            st,
            drv,
            colors,
            list: Vec::new(),
            cur: Vec::new(),
            dirty: false,
            content_emitted: false,
            buf_level: 0,
            open: false,
            advanced: false,
            saved: Vec::new(),
            spec: String::new(),
            prompt: false,
            pgid: 1,
            label: String::new(),
            user: String::new(),
            xlab: String::new(),
            ylab: String::new(),
            tlab: String::new(),
            loglab: ["0".to_string(), "0".to_string()],
            last_clip: None,
        }
    }

    /// 设备标识（原版 `PGID`）。会话层可通过 [`PlotDevice::set_id`] 改写。
    pub fn id(&self) -> i32 {
        self.pgid
    }

    /// 设定设备编号（对应 `PGOPEN` 分配 `PGID`）。
    pub fn set_id(&mut self, id: i32) {
        self.pgid = id;
    }

    /// 能力位。
    pub fn caps(&self) -> Caps {
        self.drv.caps()
    }

    // ---------------------------------------------------------------- 生命周期

    /// 打开设备（对应 `PGOPEN`）。返回是否成功。
    pub fn open(&mut self) -> Result<(), DevError> {
        if self.open {
            return Ok(());
        }
        self.drv.open()?;
        let caps = self.drv.caps();
        self.st.ci_range = (1, caps.max_ci);
        self.colors = if caps.color {
            ColorMap::standard(caps.max_ci as usize + 1)
        } else {
            ColorMap::monochrome(caps.max_ci as usize + 1)
        };
        // 初始视口 = 整页，窗口 = 0..1
        let (w, h) = (self.st.geom.page_w, self.st.geom.page_h);
        self.st.geom.set_viewport(0.0, 0.0, w, h);
        self.st.recalc_scale();
        self.drv.begin_page()?;
        self.open = true;
        self.emit_clip();
        self.content_emitted = false;
        Ok(())
    }

    /// 是否已打开（对应 `PGASK` 的 device-open 判定）。
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// 关闭设备（对应 `PGCLOSE`）。
    pub fn close(&mut self) -> Result<(), DevError> {
        if !self.open {
            return Ok(());
        }
        self.flush_line();
        self.submit();
        self.drv.present()?;
        self.drv.end_page()?;
        self.drv.close()?;
        self.open = false;
        Ok(())
    }

    /// 换页（对应 `PGPAGE`）：提交当前页并请求新页。
    /// 若当前页无实际内容（仅初始 Clip），跳过驱动层翻页以避免产生空白页。
    pub fn page(&mut self) -> Result<(), DevError> {
        if !self.open {
            return Ok(());
        }
        self.flush_line();
        self.submit();
        if self.content_emitted || self.advanced {
            // 有实际内容或曾经翻过页，正常驱动翻页
            self.drv.present()?;
            self.drv.end_page()?;
            self.drv.begin_page()?;
            self.content_emitted = false;
        }
        self.last_clip = None;
        self.emit_clip();
        self.advanced = true;
        Ok(())
    }

    /// 擦除当前页（对应 `PGERAS`）。
    pub fn erase(&mut self) -> Result<(), DevError> {
        if !self.open {
            return Ok(());
        }
        self.flush_line();
        self.submit();
        self.drv.present()?;
        self.drv.erase()?;
        self.last_clip = None;
        self.emit_clip();
        Ok(())
    }

    /// `PGBBUF`：进入缓冲层。
    pub fn buffer_on(&mut self) {
        self.buf_level += 1;
    }

    /// `PGEBUF`：退出缓冲层，层数为 0 时提交。
    pub fn buffer_off(&mut self) {
        self.buf_level -= 1;
        if self.buf_level <= 0 {
            self.buf_level = 0;
            self.flush_line();
            self.submit();
        }
    }

    /// `PGUPDT`：强制提交并呈现。
    pub fn update(&mut self) -> Result<(), DevError> {
        self.flush_line();
        self.submit();
        self.drv.present()
    }

    // ---------------------------------------------------------------- 显示列表

    /// 把累加中的折线落到显示列表。
    pub(crate) fn flush_line(&mut self) {
        if self.cur.len() >= 2 {
            let pts = std::mem::take(&mut self.cur);
            self.list.push(Prim::Stroke {
                pts,
                width: self.st.attrs.lwidth,
                style: self.st.line_style(),
                color: self.st.attrs.ci,
            });
            self.dirty = true;
        } else {
            self.cur.clear();
        }
    }

    /// 把显示列表提交给驱动（`buf_level>0` 时挂起）。
    fn submit(&mut self) {
        if self.list.is_empty() || self.buf_level > 0 {
            return;
        }
        let ctx = RenderCtx {
            colors: &self.colors,
            bg: self.bg_rgb(),
            page_h: self.st.geom.page_h,
        };
        if self.list.iter().any(|p| !matches!(p, Prim::Clip { .. })) {
            self.content_emitted = true;
        }
        self.drv.submit(&self.list, &ctx);
        self.list.clear();
        self.dirty = false;
    }

    /// 当前是否需要提交（测试用）。
    pub fn has_pending(&self) -> bool {
        self.dirty || !self.list.is_empty() || self.cur.len() >= 2
    }

    /// 未提交的图元数量（测试用）。
    pub fn pending_prims(&self) -> usize {
        self.list.len()
    }

    /// 裁剪状态若变化则追加 `Prim::Clip`。
    pub(crate) fn emit_clip(&mut self) {
        let want = if self.st.attrs.clip {
            Some(self.st.vp_rect_px())
        } else {
            None
        };
        if self.last_clip != Some(want) {
            self.list.push(Prim::Clip { rect: want });
            self.last_clip = Some(want);
            self.dirty = true;
        }
    }

    /// 临时关闭裁剪执行一段绘制（供 `PGBOX`/标签使用），结束后恢复。
    pub fn with_unclipped<T, F>(&mut self, f: F) -> T
    where
        F: FnOnce(&mut Vec<Prim>, &State) -> T,
    {
        let saved = self.st.attrs.clip;
        self.st.attrs.clip = false;
        self.emit_clip();
        let out = f(&mut self.list, &self.st);
        self.st.attrs.clip = saved;
        self.emit_clip();
        out
    }

    // ---------------------------------------------------------------- 属性

    /// `PGSCI`：设置颜色索引，返回实际生效值。
    pub fn sci(&mut self, ci: i32) -> i32 {
        let (lo, hi) = (self.st.ci_range.0 as i32, self.st.ci_range.1 as i32);
        let c = ci.clamp(lo, hi) as u16;
        self.st.attrs.ci = c;
        c as i32
    }

    /// `PGQCI`。
    pub fn qci(&self) -> i32 {
        self.st.attrs.ci as i32
    }

    /// `PGSLW`：线宽（1..=250，0 视为 1）。
    pub fn slw(&mut self, w: i32) {
        self.st.attrs.lwidth = if w <= 0 { 1.0 } else { w as f32 };
    }

    /// `PGQLW`。
    pub fn qlw(&self) -> i32 {
        self.st.attrs.lwidth as i32
    }

    /// `PGSLS`：线型。合法码 1..5 —— 1 实线、2 虚线、3 点划点划、
    /// 4 点线、5 划点点点；越界值告警后按实线处理（同 `GRSLS`）。
    pub fn sls(&mut self, s: i32) {
        self.st.attrs.lsty = if (1..=5).contains(&s) {
            s
        } else {
            self.warn("GRSLS - invalid line-style requested.");
            1
        };
    }

    /// `PGQLS`：当前线型码（1..5）。
    pub fn qls(&self) -> i32 {
        self.st.attrs.lsty
    }

    /// `PGMK`/`PGQMK`：marker 符号号。
    pub fn mark(&mut self, m: i32) {
        self.st.attrs.mark = m;
    }

    /// `PGQMK`。
    pub fn qmark(&self) -> i32 {
        self.st.attrs.mark
    }

    /// `PGSCH`：设定字符高度倍数（**绝对**，不是叠加）。
    ///
    /// 对应 `pgsch.f`：`GRCSCL = SIZE * S / 520`，其中 `S` 为面板短边
    /// （设备像素）。因此 `PGCHAS = 1.0` 时基线间距正好是 `S/40`。
    /// `SIZE <= 0` 时忽略（同原版 `GRSETC`）。
    pub fn sch(&mut self, size: f32) {
        if size <= 0.0 {
            return;
        }
        let smaller = self.st.geom.short_side();
        self.st.attrs.char_size = size;
        self.st.attrs.char_h = self.st.char_h_from_scale(size * smaller / 520.0);
    }

    /// `PGQCH`：返回最近一次 `PGSCH` 的倍数（同原版 `PGCHAS`）。
    pub fn qch(&self) -> f32 {
        self.st.attrs.char_size
    }

    /// `PGCHR`：字符宽高比。
    pub fn chr(&mut self, ratio: f32) {
        if ratio > 0.0 {
            self.st.attrs.chratio = ratio;
        }
    }

    /// `PGSCF`：字体 1..4。
    pub fn scf(&mut self, f: i32) -> i32 {
        let v = f.clamp(1, 4) as u8;
        self.st.attrs.font = v;
        v as i32
    }

    /// `PGQCF`。
    pub fn qcf(&self) -> i32 {
        self.st.attrs.font as i32
    }

    /// `PGFASS`（内部）：设定 GR 层填充样式码 1..5。
    ///
    /// 原版的 `PGFAS` 是公共块变量而非例程，此处保留一个显式入口
    /// 供 `PGARRO`/`PGHTCH` 一类的内部流程临时切换样式。
    pub fn fass(&mut self, i: i32) {
        self.st.attrs.fill = FillStyle::from_code(i);
    }

    /// GR 层填充样式码（1..5），同 `FillStyle::from_code` 的逆运算。
    pub fn grfas(&self) -> i32 {
        match self.st.attrs.fill {
            FillStyle::Solid => 1,
            FillStyle::Border => 2,
            FillStyle::Interior => 3,
            FillStyle::Hatch => 4,
            FillStyle::HatchBorder => 5,
        }
    }

    /// `PGSFS`：设定填充区样式。1=实心、2=轮廓、3=阴影线、4=交叉阴影线。
    ///
    /// 非法值照原版报警并取 2（轮廓）。
    pub fn sfs(&mut self, fs: i32) -> bool {
        if !(1..=4).contains(&fs) {
            self.warn("illegal fill-area style requested");
            self.st.attrs.fas = 2;
            false
        } else {
            self.st.attrs.fas = fs;
            true
        }
    }

    /// `PGQFS`：当前的 `PGFAS` 码（1..4）。
    pub fn qfs(&self) -> i32 {
        self.st.attrs.fas
    }

    /// `PGCLIP`：`on` 为真时裁剪到视口。
    pub fn clip(&mut self, on: bool) {
        self.st.attrs.clip = on;
        self.emit_clip();
    }

    /// `PGQCLP`。
    pub fn qclip(&self) -> bool {
        self.st.attrs.clip
    }

    /// `PGSCIR`：可用颜色索引范围。
    pub fn scir(&mut self, lo: i32, hi: i32) -> bool {
        let max = self.colors.max_index();
        if lo < 1 || hi > max || lo > hi {
            return false;
        }
        self.st.ci_range = (lo as i16, hi as i16);
        true
    }

    /// `PGQCIR`。
    pub fn qcir(&self) -> (i32, i32) {
        (self.st.ci_range.0 as i32, self.st.ci_range.1 as i32)
    }

    /// `PGSTBG`：文本背景色索引（0 表示透明）。
    pub fn stbg(&mut self, ci: i32) -> i32 {
        self.st.attrs.text_bg = ci.max(0) as u16;
        ci
    }

    /// `PGTBOX`：画文本背景框（`PGTXT`/`PGPTXT` 的不透明背景）。
    fn text_bg_box(&mut self, x: f32, y: f32, angle: f32, just: f32, text: &str) {
        if self.st.attrs.text_bg == 0 || text.trim().is_empty() {
            return;
        }
        let b = crate::text::text_box(&self.st, text, angle, just);
        let page_h = self.st.geom.page_h;
        let (x0, y0) = (b.x0 + x, page_h - (b.y1 + y));
        let (x1, y1) = (b.x1 + x, page_h - (b.y0 + y));
        let ci = self.st.attrs.text_bg;
        self.list.push(Prim::Fill {
            rings: vec![vec![
                Pt::new(x0, y0),
                Pt::new(x1, y0),
                Pt::new(x1, y1),
                Pt::new(x0, y1),
            ]],
            color: ci,
            style: FillStyle::Solid,
            width: 1.0,
            hatch: (0.0, 0.0, 0.0),
        });
    }

    /// `PGSHS`：阴影线参数（角度、间距与相位以字符高度为单位）。
    pub fn shs(&mut self, angle: f32, sep: f32, phase: f32) {
        self.st.attrs.hatch = (angle, sep, phase);
    }

    /// `PGQHS`。
    pub fn qhs(&self) -> (f32, f32, f32) {
        self.st.attrs.hatch
    }

    /// `PGSAH`：设定箭头样式。`ahfs`：1=实心、2=轮廓（其余值均按 2 处理，
    /// 同原版 `PGAHS`）；`ahang`：顶角（度）；`ahbarb`：后排切除分数。
    pub fn sah(&mut self, ahfs: i32, ahang: f32, ahbarb: f32) {
        self.st.attrs.arrow_fill = if ahfs == 1 {
            FillStyle::Solid
        } else {
            FillStyle::Border
        };
        self.st.attrs.arrow_angle = ahang;
        self.st.attrs.arrow_vent = ahbarb;
    }

    /// `PGQAH`：查询箭头样式 `(AHFS, AHANG, AHBARB)`。
    ///
    /// `AHFS` 直接用作 `PGSFS` 的入参（原版 `PGARRO` 即如此），
    /// 因此 1=实心、2=轮廓。
    pub fn qah(&self) -> (i32, f32, f32) {
        let fs = if self.st.attrs.arrow_fill == FillStyle::Solid {
            1
        } else {
            2
        };
        (fs, self.st.attrs.arrow_angle, self.st.attrs.arrow_vent)
    }

    /// 背景色（索引 0）。
    pub fn bg_rgb(&self) -> Rgb {
        self.colors.get(0)
    }

    // ---------------------------------------------------------------- 基本绘图

    /// 当前笔位置（DC 像素）。
    pub fn pen_dc(&self) -> Pt {
        self.st.pen
    }

    /// 当前笔位置（世界坐标）。
    pub fn pen_wc(&self) -> (f64, f64) {
        self.st.dc_to_wc(self.st.pen)
    }

    /// `PGMOVE`：移动笔（不画线）。
    pub fn move_to(&mut self, x: f64, y: f64, move_dc: bool) {
        self.flush_line();
        self.set_pen(x, y, move_dc);
    }

    /// `PGDRAW`：画线到 (x, y)。
    pub fn draw_to(&mut self, x: f64, y: f64, move_dc: bool) {
        let p = if move_dc {
            Pt::new(x as f32, y as f32)
        } else {
            self.st.wc_to_px(x, y)
        };
        if self.cur.is_empty() {
            let start = self.st.wc_to_px(0.0, 0.0);
            let _ = start;
            // 起点为当前笔位置（像素）
            let pen_px = self.st.dc_to_px(self.st.pen);
            self.cur.push(pen_px);
        }
        self.cur.push(p);
        self.set_pen_wc(if move_dc { self.st.px_to_wc(p) } else { (x, y) });
        if self.cur.len() >= NBUF {
            self.flush_line();
            // 续接：新折线从当前点开始
            self.cur.push(p);
        }
    }

    /// 设置笔位置（世界或 DC）。
    pub(crate) fn set_pen(&mut self, x: f64, y: f64, dc: bool) {
        if dc {
            self.st.pen = Pt::new(x as f32, y as f32);
        } else {
            self.st.pen = self.st.wc_to_dc(x, y);
        }
    }

    /// 以世界坐标设置笔位置。
    pub(crate) fn set_pen_wc(&mut self, w: (f64, f64)) {
        self.st.pen = self.st.wc_to_dc(w.0, w.1);
    }

    /// `PGLINE`：画折线。坐标为 DC 时 `dc=true`。
    pub fn line(&mut self, x: &[f64], y: &[f64], dc: bool) {
        let n = x.len().min(y.len());
        if n == 0 {
            return;
        }
        if dc {
            self.flush_line();
            let pts: Vec<Pt> = x[..n]
                .iter()
                .zip(&y[..n])
                .map(|(&a, &b)| Pt::new(a as f32, b as f32))
                .collect();
            self.push_polyline(pts);
            self.set_pen(x[n - 1], y[n - 1], true);
        } else {
            self.flush_line();
            let pts: Vec<Pt> = x[..n]
                .iter()
                .zip(&y[..n])
                .map(|(&a, &b)| self.st.wc_to_px(a, b))
                .collect();
            // PGPLOT 从当前笔位置开始连线
            if !self.st.pen_is_default() {
                let mut all = vec![self.st.dc_to_px(self.st.pen)];
                all.extend(pts);
                self.push_polyline(all);
            } else {
                self.push_polyline(pts);
            }
            self.set_pen(x[n - 1], y[n - 1], false);
        }
    }

    /// 追加一条折线到显示列表。
    pub(crate) fn push_polyline(&mut self, pts: Vec<Pt>) {
        if pts.len() < 2 {
            return;
        }
        self.emit_clip();
        self.list.push(Prim::Stroke {
            pts,
            width: self.st.attrs.lwidth,
            style: self.st.line_style(),
            color: self.st.attrs.ci,
        });
        self.dirty = true;
    }

    /// 追加一个填充多边形。
    pub(crate) fn push_fill(&mut self, rings: Vec<Vec<Pt>>) {
        if rings.is_empty() {
            return;
        }
        self.emit_clip();
        self.list
            .push(axes::fill_prim(&self.st, rings, self.st.attrs.ci));
        self.dirty = true;
    }

    /// `PLOTS`/`PGPLOT` 风格：按 `join` 决定连线与 marker。
    ///
    /// - `'L'`/`'l'`：仅用直线连接（等价 `PGLINE`）
    /// - `'P'`/`'p'`：仅在每点画当前 marker（等价 `PGPT`）
    /// - `'A'`/`'a'`：既连线又画 marker
    /// - `'M'`/`'m'`：只移动笔，不做任何绘制
    /// - `'D'`/`'d'`：从当前笔位置起续画一条线
    /// - `'H'`/`'h'`：隐线模式（本实现等同 `'A'`，由后端深度排序保证）
    ///
    /// `dc = true` 表示坐标已是设备像素（y 向上），不做世界变换。
    pub fn plot(&mut self, x: &[f64], y: &[f64], join: char, dc: bool) {
        let n = x.len().min(y.len());
        if n == 0 {
            return;
        }
        let j = join.to_ascii_uppercase();
        if j == 'M' {
            self.set_pen(x[n - 1], y[n - 1], dc);
            return;
        }
        if j == 'L' || j == 'A' || j == 'H' || j == 'D' {
            self.line(&x[..n], &y[..n], dc);
        }
        if j != 'L' && j != 'D' {
            let pts: Vec<Pt> = if dc {
                x[..n]
                    .iter()
                    .zip(&y[..n])
                    .map(|(&a, &b)| Pt::new(a as f32, b as f32))
                    .collect()
            } else {
                x[..n]
                    .iter()
                    .zip(&y[..n])
                    .map(|(&a, &b)| self.st.wc_to_px(a, b))
                    .collect()
            };
            self.markers_at(&pts);
        }
        self.set_pen(x[n - 1], y[n - 1], dc);
    }

    /// `PGMOVE`：移动笔（世界坐标）。
    pub fn move_to_wc(&mut self, x: f64, y: f64) {
        self.set_pen(x, y, false);
    }

    /// `PGDRAW`：从当前笔位置画线到世界坐标 `(x, y)`。
    pub fn draw_to_wc(&mut self, x: f64, y: f64) {
        let (px, py) = (self.st.pen.x, self.st.pen.y);
        let from = self.st.dc_to_wc(Pt::new(px, py));
        self.line(&[from.0, x], &[from.1, y], false);
    }

    /// 在给定像素位置绘制当前 marker。
    pub(crate) fn markers_at(&mut self, pts: &[Pt]) {
        if pts.is_empty() {
            return;
        }
        self.emit_clip();
        let ms = MarkerStyle {
            symbol: self.st.attrs.mark,
            height: self.st.attrs.char_h,
            ratio: self.st.attrs.chratio,
            font: self.st.attrs.font,
            orient: 0.0,
        };
        let color = self.st.attrs.ci;
        let width = self.st.attrs.lwidth.max(1.0);
        let g = match markers::build(&ms) {
            Some(g) => g,
            None => return,
        };
        // marker 几何 y 向上 → 像素 y 向下
        match g {
            markers::Geometry::Strokes(path) => {
                for p in pts {
                    let mut drawn = false;
                    for pl in &path {
                        if pl.len() < 2 {
                            continue;
                        }
                        let q: Vec<Pt> = pl.iter().map(|s| Pt::new(s.x + p.x, p.y - s.y)).collect();
                        self.list.push(Prim::Stroke {
                            pts: q,
                            width,
                            style: LineStyle::Solid,
                            color,
                        });
                        drawn = true;
                    }
                    // 零长度笔画（如 marker 1 “点”）无法用折线表达，
                    // 对应原版 GRMOVE/GRDRAW 的退化向量，用实心小圆代替。
                    if !drawn {
                        let r = (0.5 * width).max(0.75);
                        self.list.push(Prim::Fill {
                            rings: vec![dot_polygon(Pt::new(p.x, p.y), r)],
                            color,
                            style: FillStyle::Solid,
                            width,
                            hatch: (0.0, 0.0, 0.0),
                        });
                    }
                }
            }
            markers::Geometry::Fill(poly) => {
                for p in pts {
                    let q: Vec<Pt> = poly.iter().map(|s| Pt::new(s.x + p.x, p.y - s.y)).collect();
                    self.list.push(Prim::Fill {
                        rings: vec![q],
                        color,
                        style: FillStyle::Solid,
                        width,
                        hatch: (0.0, 0.0, 0.0),
                    });
                }
            }
        }
        self.dirty = true;
    }

    /// `PGPOINT`：只画 marker。
    pub fn point(&mut self, x: &[f64], y: &[f64], dc: bool) {
        let n = x.len().min(y.len());
        let pts: Vec<Pt> = if dc {
            x[..n]
                .iter()
                .zip(&y[..n])
                .map(|(&a, &b)| Pt::new(a as f32, b as f32))
                .collect()
        } else {
            x[..n]
                .iter()
                .zip(&y[..n])
                .map(|(&a, &b)| self.st.wc_to_px(a, b))
                .collect()
        };
        self.markers_at(&pts);
    }

    /// `PGPOLY`：按当前 `PGFAS` 绘制多边形。
    ///
    /// 对应原版分支：`FAS=2` 或顶点不足 3 个时只描边（从末顶点回到
    /// 首顶点）；`3`/`4` 走 `PGHTCH` 阴影线；否则实心填充。
    pub fn poly(&mut self, x: &[f64], y: &[f64], dc: bool) {
        let n = x.len().min(y.len());
        if n < 1 {
            return;
        }
        self.poly_at(x, y, dc);
        // 原版末尾总是一句 GRMOVA(XPTS(1),YPTS(1))
        self.move_to(x[0], y[0], dc);
    }

    /// `PGPOLY` 的主体（不含末尾置笔），供 `PGRECT` 的阴影线分支复用。
    pub(crate) fn poly_at(&mut self, x: &[f64], y: &[f64], dc: bool) {
        let n = x.len().min(y.len());
        let fas = self.st.attrs.fas;
        if fas == 2 || n < 3 {
            let mut xs = x[..n].to_vec();
            let mut ys = y[..n].to_vec();
            xs.push(xs[0]);
            ys.push(ys[0]);
            self.buffer_on();
            self.move_to(x[n - 1], y[n - 1], dc);
            self.line(&xs, &ys, dc);
            self.buffer_off();
            return;
        }
        let ring: Vec<Pt> = if dc {
            x[..n]
                .iter()
                .zip(&y[..n])
                .map(|(&a, &b)| Pt::new(a as f32, b as f32))
                .collect()
        } else {
            x[..n]
                .iter()
                .zip(&y[..n])
                .map(|(&a, &b)| self.st.wc_to_px(a, b))
                .collect()
        };
        let mut rings = vec![ring];
        if rings[0].first() != rings[0].last() {
            let f = *rings[0].first().unwrap();
            rings[0].push(f);
        }
        if fas == 3 || fas == 4 {
            // PGHTCH(N, X, Y, 0.0)：仅阴影线，不画边界；FAS=4 再加一次 90 度
            // （PGHTCH 的角 = PGQHS 角 + DA，故不可强置 0）
            let saved = (self.st.attrs.fill, self.st.attrs.hatch);
            self.st.attrs.fill = FillStyle::Hatch;
            self.push_fill(rings.clone());
            if fas == 4 {
                self.st.attrs.hatch.0 = saved.1 .0 + 90.0;
                self.push_fill(rings);
            }
            self.st.attrs.fill = saved.0;
            self.st.attrs.hatch = saved.1;
            return;
        }
        self.push_fill(rings);
    }

    /// 文本绘制（DC 坐标），供 `PGTXT`/`PGPTXT`/`PGLAB` 复用。
    pub fn text_dc(&mut self, x: f32, y: f32, angle: f32, just: f32, text: &str) {
        self.text_bg_box(x, y, angle, just, text);
        self.emit_clip();
        let prims = crate::text::place(&self.st, x, y, angle, just, text);
        self.list.extend(prims);
        self.dirty = true;
    }

    /// 文本绘制（世界坐标）。
    pub fn text_wc(&mut self, x: f64, y: f64, angle: f32, just: f32, text: &str) {
        let d = self.st.wc_to_dc(x, y);
        self.text_dc(d.x, d.y, angle, just, text);
    }

    /// `PGQTEXT`：查询文本包围盒（世界坐标输入，返回 DC 像素矩形）。
    pub fn qtext(&self, x: f64, y: f64, angle: f32, just: f32, text: &str) -> Rect {
        let d = self.st.wc_to_dc(x, y);
        let b = crate::text::text_box(&self.st, text, angle, just);
        Rect::new(b.x0 + d.x, b.y0 + d.y, b.x1 + d.x, b.y1 + d.y)
    }

    /// `PGBOX`：画边框（选项串 + 间隔 + 子分划）。
    pub fn box_(
        &mut self,
        xopt: &str,
        xtick: f64,
        nxsub: i32,
        yopt: &str,
        ytick: f64,
        nysub: i32,
    ) -> ((f64, i32), (f64, i32)) {
        self.flush_line();
        let saved = self.st.attrs.clip;
        self.st.attrs.clip = false;
        let r = axes::draw_box(
            &self.st,
            &mut self.list,
            xopt,
            xtick,
            nxsub,
            yopt,
            ytick,
            nysub,
        );
        self.st.attrs.clip = saved;
        self.last_clip = None;
        self.emit_clip();
        self.dirty = true;
        r
    }

    /// `PGAXIS`。
    #[allow(clippy::too_many_arguments)]
    pub fn axis(
        &mut self,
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
        self.flush_line();
        let saved = self.st.attrs.clip;
        self.st.attrs.clip = false;
        axes::draw_axis(
            &self.st,
            &mut self.list,
            opt,
            x1,
            y1,
            x2,
            y2,
            v1,
            v2,
            step,
            nsub,
            dmajl,
            dmajr,
            fmin,
            disp,
            orient,
        );
        self.st.attrs.clip = saved;
        self.last_clip = None;
        self.emit_clip();
        self.dirty = true;
    }

    /// 记录数据范围（供 `PGENV` 自动缩放）。
    pub fn note_data(&mut self, x: &[f64], y: &[f64]) {
        for (a, b) in x.iter().zip(y.iter()) {
            if a.is_finite() && b.is_finite() {
                self.st.note_extent(*a, *b);
            }
        }
    }

    /// 页面几何（供上层查询）。
    pub fn geom(&self) -> &Geom {
        &self.st.geom
    }

    /// 视口（DC 像素，左下 + 尺寸）。
    pub fn viewport_dc(&self) -> (f32, f32, f32, f32) {
        self.st.geom.vp_rect()
    }

    /// 世界窗口。
    pub fn window(&self) -> Win {
        self.st.win
    }

    /// 共享颜色表句柄（图像图元需要）。
    pub fn color_map(&self) -> Arc<ColorMap> {
        Arc::new(self.colors.clone())
    }

    /// 提交图像图元。
    pub fn draw_image(&mut self, dst: Rect, img: Arc<pgpl_core::image::Image>, smooth: bool) {
        self.flush_line();
        self.emit_clip();
        let cmap = Arc::new(self.colors.clone());
        self.list.push(Prim::Image {
            dst,
            img,
            cmap,
            smooth,
        });
        self.dirty = true;
    }

    /// 文本测量（设备像素），对应 `PGQCH`+`GRLEN` 组合。
    pub fn measure(&self, text: &str) -> f32 {
        core_text::string_width(text, &crate::text::style_of(&self.st))
    }
}

/// 状态扩展：判断笔是否仍在初始位置（PGPLOT 的 GRXPRE 语义中，
/// 首次 PGPLOT 调用不应从 (0,0) 拉出一条线）。
impl State {
    fn pen_is_default(&self) -> bool {
        self.pen.x == 0.0 && self.pen.y == 0.0
    }
}

/// 生成一个近似圆盘的闭合多边形（16 边形，像素坐标）。
///
/// 用于把 PGPLOT 的零长度“点”笔画转换为可填充的图元。
pub(crate) fn dot_polygon(c: Pt, r: f32) -> Vec<Pt> {
    (0..16)
        .map(|k| {
            let a = (k as f32) * std::f32::consts::PI / 8.0;
            Pt::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::Caps;

    /// 记录型驱动。
    #[derive(Default)]
    struct Rec {
        prims: Vec<Prim>,
        pages: u32,
        presents: u32,
        erases: u32,
    }

    impl Driver for Rec {
        fn name(&self) -> &str {
            "REC"
        }
        fn caps(&self) -> Caps {
            Caps {
                can_display: true,
                max_ci: 32,
                ..Caps::default()
            }
        }
        fn page_size(&self) -> (u32, u32) {
            (640, 480)
        }
        fn dpi(&self) -> (f32, f32) {
            (80.0, 80.0)
        }
        fn begin_page(&mut self) -> Result<(), DevError> {
            self.pages += 1;
            Ok(())
        }
        fn end_page(&mut self) -> Result<(), DevError> {
            self.prims.clear();
            Ok(())
        }
        fn erase(&mut self) -> Result<(), DevError> {
            self.erases += 1;
            Ok(())
        }
        fn present(&mut self) -> Result<(), DevError> {
            self.presents += 1;
            Ok(())
        }
        fn submit(&mut self, prims: &[Prim], _ctx: &RenderCtx<'_>) {
            self.prims.extend_from_slice(prims);
        }
    }

    fn dev() -> PlotDevice<Rec> {
        let mut d = PlotDevice::new(Rec::default());
        d.open().unwrap();
        d
    }

    #[test]
    fn open_sets_full_page_viewport() {
        let d = dev();
        let (x, y, w, h) = d.viewport_dc();
        assert_eq!((x, y, w, h), (0.0, 0.0, 640.0, 480.0));
        assert_eq!(d.drv.pages, 1);
        assert!(d.is_open());
    }

    #[test]
    fn line_is_batched_and_flushed_on_update() {
        let mut d = dev();
        let xs: Vec<f64> = (0..10).map(|i| i as f64 * 0.1).collect();
        let ys: Vec<f64> = xs.iter().map(|v| v * 2.0).collect();
        d.line(&xs, &ys, false);
        assert!(d.has_pending());
        d.update().unwrap();
        assert!(!d.has_pending());
        let strokes = d
            .drv
            .prims
            .iter()
            .filter(|p| matches!(p, Prim::Stroke { .. }))
            .count();
        assert_eq!(strokes, 1, "一条 PGLINE 应产生一条折线");
        if let Prim::Stroke { pts, .. } = &d
            .drv
            .prims
            .iter()
            .find(|p| matches!(p, Prim::Stroke { .. }))
            .unwrap()
        {
            assert_eq!(pts.len(), 10);
        }
    }

    #[test]
    fn move_breaks_the_polyline() {
        let mut d = dev();
        d.move_to(0.0, 0.0, false);
        d.draw_to(1.0, 1.0, false);
        d.move_to(0.5, 0.0, false);
        d.draw_to(0.5, 1.0, false);
        d.update().unwrap();
        let n = d
            .drv
            .prims
            .iter()
            .filter(|p| matches!(p, Prim::Stroke { .. }))
            .count();
        assert_eq!(n, 2);
    }

    #[test]
    fn attributes_affect_prims() {
        let mut d = dev();
        d.slw(3);
        d.sls(4);
        d.sci(5);
        d.line(&[0.0, 1.0], &[0.0, 1.0], false);
        d.update().unwrap();
        let p = d
            .drv
            .prims
            .iter()
            .find(|p| matches!(p, Prim::Stroke { .. }))
            .unwrap();
        if let Prim::Stroke {
            width,
            style,
            color,
            ..
        } = p
        {
            assert_eq!(*width, 3.0);
            // 码 4 = 点线，图案按绘图表面高（GRYMXA）折算：1/6 个千分之一单
            let u = d.st.geom.page_h / 1000.0;
            match style {
                LineStyle::Dash { code, pat } => {
                    assert_eq!(*code, 4);
                    assert_eq!(pat.len(), 8);
                    for (k, &v) in pat.iter().enumerate() {
                        let want = if k % 2 == 0 { u } else { 6.0 * u };
                        assert!((v - want).abs() < 1e-5, "图案段 {k}: {v} != {want}");
                    }
                }
                other => panic!("应为软件虚线，实得 {other:?}"),
            }
            assert_eq!(*color, 5);
        }
    }

    #[test]
    fn sls_accepts_codes_one_to_five() {
        let mut d = dev();
        for code in 1..=5 {
            d.sls(code);
            assert_eq!(d.qls(), code);
            // 只有码 1 是实线
            assert_eq!(d.st.line_style() == LineStyle::Solid, code == 1);
        }
        assert!(d.warnings().is_empty());
        // 越界：告警并退回实线（同 GRSLS）
        for bad in [0, -1, 6] {
            d.sls(bad);
            assert_eq!(d.qls(), 1);
        }
        assert_eq!(d.warnings().len(), 3);
    }

    #[test]
    fn color_index_is_clamped() {
        let mut d = dev();
        assert_eq!(d.sci(0), 1);
        assert_eq!(d.sci(999), 32);
        assert_eq!(d.qci(), 32);
        assert!(d.scir(1, 16));
        assert_eq!(d.sci(16), 16);
        assert_eq!(d.sci(17), 16);
        assert!(!d.scir(0, 100));
    }

    #[test]
    fn buffering_defers_submit() {
        let mut d = dev();
        d.buffer_on();
        d.line(&[0.0, 1.0], &[0.0, 1.0], false);
        d.buffer_off();
        assert!(!d.has_pending());
        assert!(d.drv.prims.iter().any(|p| matches!(p, Prim::Stroke { .. })));
    }

    #[test]
    fn page_present_and_erase() {
        let mut d = dev();
        d.line(&[0.0, 1.0], &[0.0, 1.0], false);
        d.page().unwrap();
        assert_eq!(d.drv.pages, 2);
        assert_eq!(d.drv.presents, 1);
        d.erase().unwrap();
        assert_eq!(d.drv.erases, 1);
    }

    #[test]
    fn char_height_roundtrip() {
        let mut d = dev();
        d.sch(1.0);
        let h = d.st.attrs.char_h;
        assert!(h > 1.0 && h < 40.0, "char_h={h}");
        assert!((d.qch() - 1.0).abs() < 1e-4, "qch={}", d.qch());
        d.sch(2.0);
        assert!((d.st.attrs.char_h - 2.0 * h).abs() < 1e-3);
    }

    #[test]
    fn markers_emit_strokes() {
        let mut d = dev();
        d.mark(2); // '+'
        d.point(&[0.5], &[0.5], false);
        d.update().unwrap();
        assert!(d.drv.prims.iter().any(|p| matches!(p, Prim::Stroke { .. })));
        // 实心 marker 应产生填充
        d.mark(-4);
        d.point(&[0.2], &[0.2], false);
        d.update().unwrap();
        assert!(d.drv.prims.iter().any(|p| matches!(p, Prim::Fill { .. })));
    }

    #[test]
    fn plot_join_l_only_lines() {
        let mut d = dev();
        d.mark(2);
        let before = d.drv.prims.len();
        d.plot(&[0.0, 0.5, 1.0], &[0.0, 0.5, 1.0], 'L', false);
        d.update().unwrap();
        let strokes = d.drv.prims[before..]
            .iter()
            .filter(|p| matches!(p, Prim::Stroke { .. }))
            .count();
        assert_eq!(strokes, 1, "JOIN='L' 只画线");
    }

    #[test]
    fn plot_join_a_draws_both() {
        let mut d = dev();
        d.mark(1);
        let before = d.drv.prims.len();
        d.plot(&[0.0, 0.5, 1.0], &[0.0, 0.5, 1.0], 'A', false);
        d.update().unwrap();
        let new = &d.drv.prims[before..];
        // marker 1 在核心中是一段极短的描边字形，因此联线 + 3 个 marker 至少 4 条描边
        let strokes = new
            .iter()
            .filter(|p| matches!(p, Prim::Stroke { .. }))
            .count();
        assert!(strokes >= 4, "联线与 3 个 marker 都应落地: {strokes}");
        assert!(
            new.iter()
                .any(|p| matches!(p, Prim::Stroke { pts, .. } if pts.len() > 2)),
            "应有联线折线"
        );
    }

    #[test]
    fn clip_toggle_emits_prim() {
        let mut d = dev();
        assert!(d.qclip());
        d.clip(false);
        assert!(!d.qclip());
        d.update().unwrap();
        assert!(d
            .drv
            .prims
            .iter()
            .any(|p| matches!(p, Prim::Clip { rect: None })));
        d.clip(true);
        d.update().unwrap();
        assert!(d
            .drv
            .prims
            .iter()
            .any(|p| matches!(p, Prim::Clip { rect: Some(_) })));
    }

    #[test]
    fn poly_produces_closed_fill() {
        let mut d = dev();
        d.fass(1);
        d.poly(&[0.0, 1.0, 1.0], &[0.0, 0.0, 1.0], false);
        d.update().unwrap();
        let p = d
            .drv
            .prims
            .iter()
            .find(|p| matches!(p, Prim::Fill { .. }))
            .unwrap();
        if let Prim::Fill { rings, style, .. } = p {
            assert_eq!(rings.len(), 1);
            assert_eq!(rings[0].first(), rings[0].last(), "应自动闭合");
            assert_eq!(*style, FillStyle::Solid);
        }
    }

    #[test]
    fn text_prims_use_current_font() {
        let mut d = dev();
        d.scf(3);
        d.sch(2.0);
        d.text_dc(100.0, 100.0, 0.0, 0.0, "Ab");
        d.update().unwrap();
        let strokes = d
            .drv
            .prims
            .iter()
            .filter(|p| matches!(p, Prim::Stroke { .. }))
            .count();
        assert!(strokes >= 2, "两个字符至少两段笔画");
    }

    #[test]
    fn opaque_text_bg_emits_fill_first() {
        let mut d = dev();
        d.stbg(2);
        let n = d.drv.prims.len();
        d.text_dc(100.0, 100.0, 0.0, 0.0, "Hi");
        d.update().unwrap();
        assert!(d.drv.prims[n..]
            .iter()
            .any(|p| matches!(p, Prim::Fill { .. })));
    }

    #[test]
    fn data_extent_is_recorded() {
        let mut d = dev();
        assert!(d.st.extent.is_none());
        d.note_data(&[1.0, 5.0], &[-2.0, 3.0]);
        assert_eq!(d.st.extent, Some((1.0, 5.0, -2.0, 3.0)));
    }

    #[test]
    fn close_is_idempotent() {
        let mut d = dev();
        d.close().unwrap();
        assert!(!d.is_open());
        d.close().unwrap();
        d.page().unwrap(); // 未打开时安全返回
    }
}
