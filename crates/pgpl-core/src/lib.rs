//! pgpl-core: PGPLOT 的 Rust 重写之核心渲染引擎。
//!
//! 分层位置（见 `docs/architecture.md`）:
//!
//! ```text
//!  pgpl-ffi / pgpl        C / Fortran / Rust 门面
//!  ─────────────────────────────────────────────
//!  pgpl-kern              PGPLOT 语义内核 (状态机/坐标变换/axes)
//!  pgpl-drivers           设备驱动实现 (PNG/PS/SVG/窗口/远程)
//!  ─────────────────────────────────────────────
//!  pgpl-core   ← 本 crate: 几何、颜色、Hershey 字体、光栅化、PNG 编码
//! ```
//!
//! 本 crate 只依赖 `std`，不包含任何 X11/系统图形库依赖，因此在
//! Linux/macOS/Windows 上均可纯 CPU 渲染。

#![allow(clippy::excessive_precision)]

pub mod color;
pub mod deflate;
pub mod font;
pub mod frame;
pub mod geom;
pub mod image;
pub mod markers;
pub mod png;
pub mod raster;
pub mod text;

/// 库版本（与 Cargo.toml 保持一致）。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 引擎自述字符串，用于 `pgqinf("LIBRARY")`。
pub fn library_id() -> String {
    format!("PGPLOT-RS version {}", VERSION)
}
