//! 远程显示驱动：运行在**远端服务器**（绘图代码所在机器），把内核图元
//! 经 [`crate::proto`] 协议发往本地展示端（[`crate::viewer`]），并回传
//! 交互事件。
//!
//! 与窗口驱动（`pgpl_drivers::window`）的 `XRS` 一样实现
//! [`pgpl_kern::driver::Driver`]，因此内核不需要知道图元去了哪里——
//! `PGOPEN("localhost:7777/RMT")` 后所有 `PGLINE`/`PGTEXT`/… 都会出现在
//! 本地窗口里。配合 SSH 隧道：
//!
//! ```text
//! # 本地
//! pgplot-viewer tcp:7777          # 展示端监听 7777
//! ssh -L 7777:localhost:7777 srv  # 隧道
//! # 远端
//! ./my-program                    # PGOPEN("localhost:7777/RMT")
//! ```
//!
//! 协议只传图元（文字/marker 已由内核离散化），无任何 X11/Wayland/VNC
//! 依赖；事件（游标/按键）由展示端回传，支撑 `PGBAND`/`PGCURS`。
//!
//! 断线语义：任何发送失败视为连接断开（后续 `submit` 静默丢弃），
//! `wait_event` 返回 `None`，与原版设备断开时 `PGBAND < 1` 一致。

use std::io::{self, Read, Write};
use std::net::TcpStream;

use pgpl_kern::driver::{Caps, DevError, Driver, Event, Prim, RenderCtx};

use crate::proto::{self, ToRemote, ToViewer};

/// 页面像素尺寸（与 PNG/窗口驱动一致）。
pub const PAGE: (u32, u32) = (850, 680);
/// 页面分辨率（像素/英寸）。
pub const DPI: f32 = 85.0;

/// 双向字节流抽象（TCP 与 Unix socket 共用）。
pub trait Stream: Read + Write {
    fn set_nonblocking(&self, nonblock: bool) -> io::Result<()>;

    /// 克隆底层 socket（展示端拆分读端/写端用）。
    fn try_clone(&self) -> io::Result<Box<dyn Stream + Send>>;
}

impl Stream for TcpStream {
    fn set_nonblocking(&self, nonblock: bool) -> io::Result<()> {
        TcpStream::set_nonblocking(self, nonblock)
    }

    fn try_clone(&self) -> io::Result<Box<dyn Stream + Send>> {
        Ok(Box::new(TcpStream::try_clone(self)?))
    }
}

#[cfg(unix)]
impl Stream for std::os::unix::net::UnixStream {
    fn set_nonblocking(&self, nonblock: bool) -> io::Result<()> {
        std::os::unix::net::UnixStream::set_nonblocking(self, nonblock)
    }

    fn try_clone(&self) -> io::Result<Box<dyn Stream + Send>> {
        Ok(Box::new(std::os::unix::net::UnixStream::try_clone(self)?))
    }
}

/// 按地址建立连接。
///
/// 地址形式：`tcp:host:port` / `unix:/path` 显式指定；无前缀时含 `:`
/// 视为 `host:port`（TCP），否则视为 Unix socket 路径（仅 unix 平台）。
pub fn connect(addr: &str) -> io::Result<Box<dyn Stream + Send>> {
    if let Some(p) = addr.strip_prefix("tcp:") {
        return Ok(Box::new(TcpStream::connect(p)?));
    }
    #[cfg(unix)]
    {
        if let Some(p) = addr.strip_prefix("unix:") {
            return Ok(Box::new(std::os::unix::net::UnixStream::connect(p)?));
        }
    }
    if addr.contains(':') {
        Ok(Box::new(TcpStream::connect(addr)?))
    } else {
        #[cfg(unix)]
        {
            Ok(Box::new(std::os::unix::net::UnixStream::connect(addr)?))
        }
        #[cfg(not(unix))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "unix socket 仅在 unix 平台可用",
            ))
        }
    }
}

/// 远程显示驱动（`RMT`）。
pub struct RemoteDriver {
    addr: String,
    st: Option<Box<dyn Stream + Send>>,
    /// 接收缓冲：`poll` 需要非阻塞读取，而帧头/帧体可能分多次到达，
    /// 统一先攒进缓冲再解析，避免 `read_exact` 在非阻塞模式丢字节。
    rbuf: Vec<u8>,
}

impl RemoteDriver {
    /// 构造驱动（`open` 时才真正连接）。
    pub fn new(addr: impl Into<String>) -> RemoteDriver {
        RemoteDriver {
            addr: addr.into(),
            st: None,
            rbuf: Vec::new(),
        }
    }

    fn send(&mut self, msg: &ToViewer) {
        if let Some(st) = self.st.as_mut() {
            let (ty, payload) = proto::enc_to_viewer(msg);
            if proto::write_frame(st, ty, &payload).is_err() {
                self.st = None;
            }
        }
    }

    /// 从接收缓冲解析出一帧（不足则返回 `None`）。
    fn try_frame(rbuf: &mut Vec<u8>) -> Option<(u8, Vec<u8>)> {
        if rbuf.len() < 5 {
            return None;
        }
        let len = u32::from_le_bytes([rbuf[1], rbuf[2], rbuf[3], rbuf[4]]) as usize;
        if rbuf.len() < 5 + len {
            return None;
        }
        let ty = rbuf[0];
        let payload: Vec<u8> = rbuf[5..5 + len].to_vec();
        rbuf.drain(..5 + len);
        Some((ty, payload))
    }

    fn map_event(&self, ty: u8, payload: &[u8]) -> Option<Event> {
        match proto::dec_to_remote(ty, payload) {
            Ok(ToRemote::Cursor { x, y }) => Some(Event::Cursor { x, y }),
            Ok(ToRemote::Key(k)) => Some(Event::Key(k)),
            Err(_) => None,
        }
    }
}

impl Driver for RemoteDriver {
    fn name(&self) -> &str {
        "RMT"
    }

    fn caps(&self) -> Caps {
        Caps {
            can_display: true,
            can_hardcopy: false,
            multi_page: true,
            color: true,
            alpha: false,
            can_erase: true,
            interactive: true,
            can_scroll: false,
            max_ci: 255,
        }
    }

    fn page_size(&self) -> (u32, u32) {
        PAGE
    }

    fn dpi(&self) -> (f32, f32) {
        (DPI, DPI)
    }

    fn max_surface(&self) -> (f32, f32) {
        (PAGE.0 as f32, PAGE.1 as f32)
    }

    fn open(&mut self) -> Result<(), DevError> {
        match connect(&self.addr) {
            Ok(st) => {
                self.st = Some(st);
                self.rbuf.clear();
                self.send(&ToViewer::Open {
                    w: PAGE.0,
                    h: PAGE.1,
                    dpix: DPI,
                    dpiy: DPI,
                });
                if self.st.is_some() {
                    Ok(())
                } else {
                    Err(DevError::Open("connection lost while opening".into()))
                }
            }
            Err(e) => Err(DevError::Open(format!(
                "cannot reach viewer {}: {e}",
                self.addr
            ))),
        }
    }

    fn begin_page(&mut self) -> Result<(), DevError> {
        self.send(&ToViewer::BeginPage);
        Ok(())
    }

    fn submit(&mut self, prims: &[Prim], ctx: &RenderCtx<'_>) {
        self.send(&ToViewer::Prims {
            bg: ctx.bg,
            page_h: ctx.page_h,
            cmap: ctx.colors.table_rgb().to_vec(),
            prims: prims.to_vec(),
        });
    }

    fn erase(&mut self) -> Result<(), DevError> {
        self.send(&ToViewer::Erase);
        Ok(())
    }

    fn present(&mut self) -> Result<(), DevError> {
        self.send(&ToViewer::Present);
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), DevError> {
        self.send(&ToViewer::EndPage);
        Ok(())
    }

    fn close(&mut self) -> Result<(), DevError> {
        self.send(&ToViewer::Close);
        self.st = None;
        Ok(())
    }

    fn poll(&mut self) -> Option<Event> {
        let st = self.st.as_mut()?;
        let _ = st.set_nonblocking(true);
        let mut buf = [0u8; 4096];
        loop {
            match st.read(&mut buf) {
                Ok(0) => {
                    self.st = None;
                    return None;
                }
                Ok(n) => self.rbuf.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.st = None;
                    return None;
                }
            }
        }
        let _ = st.set_nonblocking(false);
        let (ty, p) = Self::try_frame(&mut self.rbuf)?;
        self.map_event(ty, &p)
    }

    fn wait_event(&mut self) -> Option<Event> {
        let mut buf = [0u8; 4096];
        loop {
            if let Some((ty, p)) = Self::try_frame(&mut self.rbuf) {
                return self.map_event(ty, &p);
            }
            let st = self.st.as_mut()?;
            match st.read(&mut buf) {
                Ok(0) => {
                    self.st = None;
                    return None;
                }
                Ok(n) => self.rbuf.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.st = None;
                    return None;
                }
            }
        }
    }

    /// 远端不回传像素，无法计算校验和。
    fn checksum(&self) -> u64 {
        0
    }
}
