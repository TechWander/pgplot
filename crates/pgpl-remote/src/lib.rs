//! pgplot-rs 远程绘图：把绘图指令（内核图元）经 TCP / Unix socket 传到
//! 本地展示端渲染显示，作用类似 X11 forwarding，但：
//!
//! - 自定义轻量协议，只传图元流，无 X11/Wayland/VNC 依赖；
//! - 只需一条 SSH 通道：`ssh -L 7777:localhost:7777 server` 后把远端
//!   `PGOPEN` 规格串写成 `"localhost:7777/RMT"`（本地再起
//!   `pgplot-viewer tcp:7777` 即可看到窗口）；
//! - 本地渲染复用 [`pgpl_drivers::rasterize`] 与窗口 UI（纯 CPU blit）。
//!
//! # 模块
//!
//! - [`proto`]：帧格式、消息、图元/色表编解码；
//! - [`driver`]：[`RemoteDriver`] —— 实现 [`pgpl_kern::driver::Driver`]，
//!   运行在**远端**，把图元发往展示端；
//! - [`viewer`]：展示端服务（`tcp:`/`unix:` 监听，接收图元光栅化后
//!   显示或写 PNG）；
//! - [`spec_ext`]：`"host:port/RMT"` 规格串工厂 + 设备类型注册。
//!
//! # 协议概要
//!
//! 帧格式 `[type: u8][len: u32 LE][payload]`。远端 → 展示端方向：
//! `Open/BeginPage/Prims/Present/EndPage/Erase/Close`；展示端 → 远端方向
//! 回传交互事件 `Cursor/Key`（对应 `PGBAND`/`PGCURS`）。
//!
//! # 事件模型
//!
//! 展示端是唯一的事件源（本地窗口），远端 [`RemoteDriver::poll`] /
//! [`RemoteDriver::wait_event`] 拉取。连接断开时 `wait_event` 返回
//! `None`，与原版设备断开语义一致。

pub mod driver;
pub mod proto;
pub mod spec_ext;
pub mod viewer;

pub use driver::RemoteDriver;
pub use spec_ext::{open_spec, register_all};
