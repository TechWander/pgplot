//! 后端驱动抽象层。
//!
//! # 设计要点
//!
//! 内核（[`crate::device::PlotDevice`]）把全部 PG* 调用**消隐为三类设备像素
//! 图元**：描边折线、填充环集、索引图像。文本与 marker 由内核借助
//! [`pgpl_core::font`]（Hershey 字形）自行离散化，因此：
//!
//! - 光栅后端（PNG/PPM/窗口/远程）直接调用 [`pgpl_core::raster`] 渲染；
//! - 矢量后端（PostScript/SVG）把同一批图元序列化为 `moveto/lineto/stroke`，
//!   这与原版 PGPLOT 的 PS 驱动做法一致（它同样内嵌 Hershey 矢量字形）；
//! - 元文件后端把图元流原样落盘，可被 [`crate::metafile`] 回放到任意设备。
//!
//! 坐标约定：**像素、原点在页面左上角、y 向下**（即帧缓冲约定）。
//! 内核在世界坐标 → 设备坐标（y 向上）→ 像素的变换中一次性完成翻转，
//! 使光栅后端无需再做整幅翻转。矢量后端按需 `y_out = page_h - y` 还原。

use std::sync::Arc;

use pgpl_core::color::{ColorMap, Rgb};
use pgpl_core::geom::{Pt, Rect};
use pgpl_core::image::Image;

/// 线型。对应 GR 层的 `GRSTYL` + `GRDASH` + `GRPATN`。
///
/// PGPLOT 只有五种线型，码 1..5：1 实线、2 虚线、3 点划点划、4 点线、
/// 5 划点点点。具备硬件虚线的设备直接拿到码，其余由 GRPCKG 用 8 段图案
/// 软件画虚线（见 `grsls.f` 的 `PATERN`）：长度以千分之一**绘图表面高**
/// （`GRYMXA`）为单位，第 1/3/5/7 段落笔、第 2/4/6/8 段抬笔。本枚举保存
/// 折算后的像素图案，因此构造时必须给出页面高。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineStyle {
    /// 实线（码 1，等价于 `GRDASH = .FALSE.`）
    Solid,
    /// 软件虚线：`code` 为原始线型码（2..5），`pat` 为像素长度图案
    Dash { code: u8, pat: [f32; 8] },
}

/// GR 层 `PATERN(8,5)` 软件虚线图案表，索引 = 线型码，单位千分之一页面高。
///
/// 码 1 在原版中不装载图案表（始终实线），此处保留全 10 以便对照。
pub const PATTERN: [[f32; 8]; 6] = [
    [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [10.0, 10.0, 10.0, 10.0, 10.0, 10.0, 10.0, 10.0],
    [10.0, 10.0, 10.0, 10.0, 10.0, 10.0, 10.0, 10.0],
    [8.0, 6.0, 1.0, 6.0, 8.0, 6.0, 1.0, 6.0],
    [1.0, 6.0, 1.0, 6.0, 1.0, 6.0, 1.0, 6.0],
    [8.0, 6.0, 1.0, 6.0, 1.0, 6.0, 1.0, 6.0],
];

impl LineStyle {
    /// 由线型码与绘图表面高（像素，即 `GRYMXA`）构造，对应 `GRSLS`
    /// 装载图案表那一段。码 1 与越界码都得到 [`LineStyle::Solid`]
    /// （越界应先由调用方告警，与原版一致）。
    pub fn from_code(code: i32, surface_h: f32) -> LineStyle {
        if !(2..=5).contains(&code) {
            return LineStyle::Solid;
        }
        let scale = surface_h / 1000.0;
        let mut pat = [0.0f32; 8];
        for l in 0..8 {
            pat[l] = PATTERN[code as usize][l] * scale;
        }
        LineStyle::Dash {
            code: code as u8,
            pat,
        }
    }

    /// 线型码 1..5，对应 `PGQLS`/`GRQLS`。
    pub fn code(self) -> i32 {
        match self {
            LineStyle::Solid => 1,
            LineStyle::Dash { code, .. } => code as i32,
        }
    }

    /// 折算成核心光栅层的虚线参数。
    ///
    /// `width` 为线宽（像素）：`GRLIN1` 用 `SCALE = SQRT(GRWIDT)` 放大图案，
    /// 使粗线的疏密与视觉宽度匹配，这里沿用该做法。
    pub fn dash(self, width: f32) -> Option<pgpl_core::raster::Dash> {
        match self {
            LineStyle::Solid => None,
            LineStyle::Dash { pat, .. } => {
                let scale = width.max(0.0).sqrt();
                Some(pgpl_core::raster::Dash {
                    pattern: pat.iter().map(|v| v * scale).collect(),
                    offset: 0.0,
                })
            }
        }
    }
}

/// 填充区样式，对应 PGPLOT `PGFAS`/`GRFAS` 的取值 1..5。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FillStyle {
    /// 1: 实心
    Solid,
    /// 2: 仅边界
    Border,
    /// 3: 仅内部（不画边界）
    Interior,
    /// 4: 阴影线
    Hatch,
    /// 5: 阴影线 + 边界
    HatchBorder,
}

impl FillStyle {
    /// 由 PGPLOT 整数码构造（越界回落到 [`FillStyle::Solid`]）。
    pub fn from_code(i: i32) -> FillStyle {
        match i {
            2 => FillStyle::Border,
            3 => FillStyle::Interior,
            4 => FillStyle::Hatch,
            5 => FillStyle::HatchBorder,
            _ => FillStyle::Solid,
        }
    }

    /// 是否需要绘制边界线。
    pub fn stroked(self) -> bool {
        matches!(self, FillStyle::Border | FillStyle::HatchBorder)
    }

    /// 是否需要填充内部。
    pub fn filled(self) -> bool {
        matches!(self, FillStyle::Solid | FillStyle::Interior)
    }

    /// 是否需要阴影线。
    pub fn hatched(self) -> bool {
        matches!(self, FillStyle::Hatch | FillStyle::HatchBorder)
    }
}

/// 一个已消隐的图元。
#[derive(Clone, Debug)]
pub enum Prim {
    /// 折线描边（`pts` 为像素坐标，顺序即绘制顺序）。
    Stroke {
        pts: Vec<Pt>,
        width: f32,
        style: LineStyle,
        color: u16,
    },
    /// 多边形填充：`rings` 中每个环独立闭合，采用非零环绕规则，
    /// 因此带孔图形只需把内环反向。
    Fill {
        rings: Vec<Vec<Pt>>,
        color: u16,
        style: FillStyle,
        width: f32,
        /// 阴影线参数：(角度 deg, 间距 px, 相位 px)
        hatch: (f32, f32, f32),
    },
    /// 索引图像贴放到目标矩形 `dst`（像素）。
    Image {
        dst: Rect,
        img: Arc<Image>,
        cmap: Arc<ColorMap>,
        smooth: bool,
    },
    /// 裁剪状态切换：`Some((x0,y0,x1,y1))` 为像素矩形，`None` 为整页。
    ///
    /// 对应原版 `PGSCLP`/`GRAREA`。光栅后端设置帧缓冲裁剪框，
    /// PS/SVG 后端用 `gsave/clip` 与 `clip-path` 实现。
    Clip { rect: Option<(f32, f32, f32, f32)> },
}

/// 设备能力，对应原版驱动的 `GREDIT` 功能码查询结果。
#[derive(Clone, Copy, Debug)]
pub struct Caps {
    /// 可以在屏幕上显示（影响 `PGASK`/提示行为）
    pub can_display: bool,
    /// 可以硬拷贝（文件输出）
    pub can_hardcopy: bool,
    /// 支持多页
    pub multi_page: bool,
    /// 支持颜色（否则只有单色表）
    pub color: bool,
    /// 支持 alpha 通道（PNG/窗口支持，PS 部分支持）
    pub alpha: bool,
    /// 可擦除当前画面（PGERAS 有效）
    pub can_erase: bool,
    /// 可查询/接收交互事件（游标、按钮）
    pub interactive: bool,
    /// 支持画面滚动（`PGSCRN`；对应 `GRGCAP` 第 11 字符 `'S'`）
    pub can_scroll: bool,
    /// 最大颜色索引
    pub max_ci: i16,
}

impl Default for Caps {
    fn default() -> Caps {
        Caps {
            can_display: false,
            can_hardcopy: true,
            multi_page: true,
            color: true,
            alpha: false,
            can_erase: true,
            interactive: false,
            can_scroll: false,
            max_ci: 32,
        }
    }
}

/// 交互事件（供 `PGCURS`/`PGREDG` 使用）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// 游标移动到像素 (x, y)
    Cursor { x: f32, y: f32 },
    /// 按键/点击，返回字符码
    Key(u8),
}

/// 渲染上下文：图元里的 `color` 是色表索引，需要色表才能落地。
pub struct RenderCtx<'a> {
    /// 当前颜色表
    pub colors: &'a ColorMap,
    /// 背景色
    pub bg: Rgb,
    /// 页面高度（像素），供矢量后端翻转 y 使用
    pub page_h: f32,
}

/// 后端驱动。所有方法都接收**设备像素**坐标。
///
/// 生命周期：`open` → (`new_page` → `submit`* → `present` → `end_page`)* → `close`。
pub trait Driver {
    /// 设备类型字符串，例如 `"PNG"`、`"/X11"`、`"-PS/CPS"`。
    fn name(&self) -> &str;

    /// 能力位。
    fn caps(&self) -> Caps;

    /// 页面尺寸（像素）。
    fn page_size(&self) -> (u32, u32);

    /// 每英寸像素数（影响 `PGQCR`、字符高度换算）。
    fn dpi(&self) -> (f32, f32);

    /// 视图表面的最大可用尺寸（像素），对应 `GRSIZE` 的 `XSMAX/YSMAX`。
    ///
    /// 返回 `(0.0, 0.0)` 表示不设上限（`PGPAP` 会跳过该项约束）。
    fn max_surface(&self) -> (f32, f32) {
        (0.0, 0.0)
    }

    /// 打开设备（分配缓冲、创建文件等）。
    fn open(&mut self) -> Result<(), DevError> {
        Ok(())
    }

    /// 开始新的一页：清空画面。
    fn begin_page(&mut self) -> Result<(), DevError> {
        Ok(())
    }

    /// 结束当前页（写出文件等）。
    fn end_page(&mut self) -> Result<(), DevError> {
        Ok(())
    }

    /// 提交一批图元。
    fn submit(&mut self, prims: &[Prim], ctx: &RenderCtx<'_>);

    /// 擦除当前内容（`PGERAS`）。
    fn erase(&mut self) -> Result<(), DevError> {
        self.begin_page()
    }

    /// 把当前画面呈现出去（刷新窗口 / 落盘）。
    fn present(&mut self) -> Result<(), DevError> {
        Ok(())
    }

    /// 关闭设备并释放资源。
    fn close(&mut self) -> Result<(), DevError> {
        Ok(())
    }

    /// 非阻塞轮询一个交互事件；无事件返回 `None`。
    fn poll(&mut self) -> Option<Event> {
        None
    }

    /// 阻塞等待下一个交互事件；不支持交互的驱动返回 `None`（立即返回）。
    ///
    /// [`crate::inquire`] 的 `PGBAND` 橡皮筋循环用它取事件。
    fn wait_event(&mut self) -> Option<Event> {
        self.poll()
    }

    /// 阻塞等待游标位置，返回世界坐标所需的像素位置。
    ///
    /// 返回 `None` 表示设备不支持交互。默认实现不阻塞。
    fn wait_cursor(&mut self) -> Option<(f32, f32)> {
        None
    }

    /// 滚动当前画面（`PGSCRN`），位移以设备像素计。未实现返回 `false`。
    fn scroll(&mut self, _dx: f32, _dy: f32) -> bool {
        false
    }

    /// 画面校验和，用于测试与元文件回放比对。
    fn checksum(&self) -> u64 {
        0
    }
}

/// 设备层错误。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DevError {
    /// 打开失败（文件不可写、显示环境缺失等）
    Open(String),
    /// 写失败
    Io(String),
    /// 当前设备不支持该操作
    Unsupported(&'static str),
}

impl std::fmt::Display for DevError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DevError::Open(s) => write!(f, "device open failed: {s}"),
            DevError::Io(s) => write!(f, "device I/O error: {s}"),
            DevError::Unsupported(s) => write!(f, "operation not supported: {s}"),
        }
    }
}

impl From<std::io::Error> for DevError {
    fn from(e: std::io::Error) -> DevError {
        DevError::Io(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_style_code_roundtrip() {
        assert_eq!(FillStyle::from_code(1), FillStyle::Solid);
        assert_eq!(FillStyle::from_code(2), FillStyle::Border);
        assert_eq!(FillStyle::from_code(5), FillStyle::HatchBorder);
        // 越界回落
        assert_eq!(FillStyle::from_code(0), FillStyle::Solid);
        assert_eq!(FillStyle::from_code(99), FillStyle::Solid);
        assert!(FillStyle::Border.stroked() && !FillStyle::Border.filled());
        assert!(FillStyle::HatchBorder.stroked() && FillStyle::HatchBorder.hatched());
        assert!(FillStyle::Interior.filled() && !FillStyle::Interior.stroked());
    }

    /// 记录型驱动：用于内核单测断言图元流。
    struct Recording {
        prims: Vec<Prim>,
        pages: u32,
    }

    impl Driver for Recording {
        fn name(&self) -> &str {
            "RECORD"
        }
        fn caps(&self) -> Caps {
            Caps::default()
        }
        fn page_size(&self) -> (u32, u32) {
            (640, 480)
        }
        fn dpi(&self) -> (f32, f32) {
            (80.0, 80.0)
        }
        fn begin_page(&mut self) -> Result<(), DevError> {
            self.pages += 1;
            self.prims.clear();
            Ok(())
        }
        fn submit(&mut self, prims: &[Prim], _ctx: &RenderCtx<'_>) {
            self.prims.extend_from_slice(prims);
        }
    }

    #[test]
    fn trait_object_is_object_safe() {
        let mut d: Box<dyn Driver + Send> = Box::new(Recording {
            prims: Vec::new(),
            pages: 0,
        });
        d.begin_page().unwrap();
        let cmap = Arc::new(ColorMap::standard(16));
        let ctx = RenderCtx {
            colors: &cmap,
            bg: Rgb::new(0, 0, 0),
            page_h: 480.0,
        };
        d.submit(
            &[Prim::Stroke {
                pts: vec![Pt::new(1.0, 2.0), Pt::new(3.0, 4.0)],
                width: 1.0,
                style: LineStyle::Solid,
                color: 1,
            }],
            &ctx,
        );
        assert_eq!(d.poll(), None);
        assert_eq!(d.wait_cursor(), None);
        assert_eq!(d.checksum(), 0);
        assert_eq!(d.name(), "RECORD");
        d.close().unwrap();
    }
}
