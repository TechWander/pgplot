//! pgplot-rs 设备驱动层：内核图元 (`pgpl-kern::driver::Prim`) 到具体
//! 输出介质的落地实现。
//!
//! # 模块
//!
//! - [`rasterize`]：图元 → 像素 ( `pgpl_core::Frame` )，光栅后端共用；
//! - [`png`] / [`ppm`]：PNG / PPM 光栅文件驱动（原版 pngdriver 规格）；
//! - [`ps`]：PostScript 矢量驱动（原版 psdriv 规格，`/PS` `/PSP` `/CPS` `/CPSP`）；
//! - [`svg`]：SVG 矢量驱动；
//! - [`spec`]：`PGOPEN` 规格串解析 + 驱动工厂 + 设备类型注册；
//! - `window` ( feature `window` )：本地窗口显示驱动（winit + softbuffer）。
//!
//! # 与原版分层的一致性
//!
//! 原版 PGPLOT 的驱动 ( `gdriver/*.f` ) 接收 GR 层的 `GRMOVA/GRLINA/...`
//! 调用；本实现把 GR 层收窄为一组已消隐的图元，文件驱动据此直接输出，
//! 逻辑等价但更利于多后端一致。

pub mod png;
pub mod ppm;
pub mod ps;
pub mod rasterize;
pub mod spec;
pub mod svg;

#[cfg(feature = "window")]
pub mod window;

pub use png::PngDriver;
pub use ppm::PpmDriver;
pub use ps::{Orient, PsDriver};
pub use svg::SvgDriver;
