//! `pgpl` —— pgplot-rs 的原生 Rust 门面（facade）crate。
//!
//! 本 crate 把三层架构的四个内层 crate 汇聚到一个入口，供 Rust 程序
//! 以 idiomatic 方式直接绘图，无需自行拼装 [`Driver`] 与 [`PlotDevice`]：
//!
//! ```text
//! pgpl-core    图元 / 光栅化 / 字体 / 颜色 / 几何（最底层）
//!    ↑
//! pgpl-kern    PGPLOT 5.2 语义状态机（PlotDevice：env/plot/text/color…）
//!    ↑
//! pgpl-drivers PNG/PPM/PS/SVG/窗口 设备驱动 + 规格串工厂
//!    ↑
//! pgpl-remote  /RMT 远程绘图协议（叠加在 drivers 的工厂之上）
//!    ↑
//! pgpl（本 crate）—— 把上面几层重导出并加 open()/plot() 便捷函数
//! ```
//!
//! # 快速上手
//!
//! 一次性绘图（自动打开设备、执行闭包、关闭并提交产物）：
//!
//! ```no_run
//! // 画一条正弦曲线到 PNG。
//! pgpl::plot("/tmp/sinusoid.png/PNG", |pg| {
//!     pg.env(0.0, 6.283_185, -1.0, 1.0, 0, 0);
//!     let xs: Vec<f64> = (0..=200).map(|i| i as f64 * 6.283_185 / 200.0).collect();
//!     let ys: Vec<f64> = xs.iter().map(|x| x.sin()).collect();
//!     pg.sci(2);
//!     pg.plot(&xs, &ys, 'A', false);
//! })
//! .unwrap();
//! ```
//!
//! 或持有 [`Plot`] 句柄、跨多次调用增量绘制，最后显式 [`Plot::close`]：
//!
//! ```no_run
//! let mut pg = pgpl::open("/tmp/held.svg/SVG").unwrap();
//! pg.env(0.0, 10.0, 0.0, 100.0, 0, 0);
//! let xs: Vec<f64> = (0..=10).map(|i| i as f64).collect();
//! let ys: Vec<f64> = xs.iter().map(|x| x * x).collect();
//! pg.plot(&xs, &ys, 'A', false);
//! pg.close().unwrap();
//! ```
//!
//! # 设备规格串
//!
//! 与原版 PGPLOT 一致：`"文件名/类型"`，例如 `"/tmp/a.png/PNG"`、
//! `"fig/SVG"`、`"out.ps/CPSP"`；省略类型时按扩展名推断。远程设备用
//! `"host:port/RMT"` 或 `"unix:/path/sock/RMT"`（见 [`open`] 与远程文档）。

// 内层各层以原名重导出，用户可 `use pgpl::pgpl_kern::...` 或直接依赖底层 crate。
pub use pgpl_core;
pub use pgpl_drivers;
pub use pgpl_kern;
pub use pgpl_remote;

// 常用类型直导，省去用户书写长路径。
pub use pgpl_kern::device::PlotDevice;
pub use pgpl_kern::driver::{Caps, DevError, Driver, Event, FillStyle, LineStyle, Prim, RenderCtx};

/// 一个已打开的可绘图设备：[`PlotDevice`] 以“堆分配 + 动态分发”的驱动为参数。
///
/// 之所以固定 `Box<dyn Driver + Send>`，是因为 [`open`] 依据运行期规格串选择
/// 具体驱动类型；`Send` 便于把句柄跨线程移交（例如交给展示循环线程）。
pub type Plot = PlotDevice<Box<dyn Driver + Send>>;

/// 依据设备规格串创建并打开一个绘图设备。
///
/// 先登记全部设备类型（幂等），再由规格串工厂实例化驱动，最后调用
/// [`PlotDevice::open`] 完成页面初始化。失败返回 [`DevError`]。
pub fn open(spec: &str) -> Result<Plot, DevError> {
    pgpl_remote::register_all();
    let drv = pgpl_remote::open_spec(spec)?;
    let mut pg = PlotDevice::new(drv);
    pg.open()?;
    Ok(pg)
}

/// 在临时设备上执行 `draw` 闭包，随后自动关闭并提交产物。
///
/// 适合“一次算完、一次落盘”的场景；需要跨作用域保活句柄时改用 [`open`]。
pub fn plot<F: FnOnce(&mut Plot)>(spec: &str, draw: F) -> Result<(), DevError> {
    let mut pg = open(spec)?;
    draw(&mut pg);
    pg.close()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_and_plot_write_png() {
        // 端到端跑通门面 API：产物应为合法 PNG。
        let path = format!("/tmp/pgpl_facade_{}.png", std::process::id());
        let spec = format!("{path}/PNG");
        plot(&spec, |pg| {
            pg.env(0.0, 1.0, 0.0, 1.0, 0, 0);
            let xs = [0.0f64, 0.5, 1.0];
            let ys = [0.0f64, 1.0, 0.0];
            pg.plot(&xs, &ys, 'A', false);
        })
        .expect("plot 应成功");
        let bytes = std::fs::read(&path).expect("缺少 PNG 产物");
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "非法 PNG 签名");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn open_bad_spec_errors() {
        // 未知设备类型应报错而非 panic。
        assert!(open("/tmp/should_fail.NOPE").is_err());
    }
}
