//! `pgpl-kern`：PGPLOT 语义内核。
//!
//! 本 crate 在 [`pgpl_core`] 的光栅/字体/几何原语之上实现 PGPLOT 5.2 的
//! 完整状态机：设备层次、视口与窗口、坐标轴与刻度、文本转义、颜色表、
//! 参数化曲线、图像与等值线等 `PG*` 例程。
//!
//! 架构分层：
//! - [`driver`]：后端驱动抽象（[`driver::Driver`]）与设备像素图元（[`driver::Prim`]）
//! - [`state`]：几何 / 窗口 / 缩放 / 属性状态（[`state::State`]）
//! - [`device`]：状态机主体 [`device::PlotDevice`]
//! - [`axes`] / [`text`] / [`env`] / [`color`] / [`plot`] / [`inquire`] / [`image`]：`PG*` 例程分组实现
//!
//! 典型用法：
//!
//! ```no_run
//! use pgpl_kern::device::PlotDevice;
//! use pgpl_kern::driver::{Caps, Driver, Prim, RenderCtx};
//!
//! #[derive(Default)]
//! struct Null;
//! impl Driver for Null {
//!     fn name(&self) -> &str {
//!         "NULL"
//!     }
//!     fn caps(&self) -> Caps {
//!         Caps::default()
//!     }
//!     fn page_size(&self) -> (u32, u32) {
//!         (640, 480)
//!     }
//!     fn dpi(&self) -> (f32, f32) {
//!         (100.0, 100.0)
//!     }
//!     fn submit(&mut self, _prims: &[Prim], _ctx: &RenderCtx<'_>) {}
//! }
//!
//! let mut pg = PlotDevice::new(Null);
//! pg.open().unwrap();
//! pg.env(0.0, 10.0, 0.0, 100.0, 0, 0);
//! let xs: Vec<f64> = (0..=10).map(|i| i as f64).collect();
//! let ys: Vec<f64> = xs.iter().map(|x| x * x).collect();
//! pg.plot(&xs, &ys, 'A', false);
//! pg.close().unwrap();
//! ```

pub mod axes;
pub mod color;
pub mod device;
pub mod driver;
pub mod env;
pub mod image;
pub mod inquire;
pub mod plot;
pub mod session;
pub mod state;
pub mod tbox;
pub mod text;

pub use axes::nice_interval as rnd;
pub use device::PlotDevice;
pub use driver::{Caps, DevError, Driver, Event, FillStyle, LineStyle, Prim, RenderCtx};
pub use image::{levels_auto, rnge};
pub use inquire::{CursorHit, DevType};
pub use plot::SavedAttrs;
pub use state::{Geom, State, Win};
