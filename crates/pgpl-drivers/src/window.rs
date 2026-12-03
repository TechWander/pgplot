//! 本地窗口显示驱动（feature `window`）。
//!
//! 渲染仍是纯 CPU 光栅（[`crate::rasterize`]），窗口系统只负责把
//! 像素缓冲 blit 到屏幕（softbuffer），因此：
//!
//! - 不依赖 GLX/XRender 等 X11 扩展，也不要求 Wayland 合成器协议；
//! - 同一套代码在 X11 / Wayland / Windows / macOS 上均可编译运行；
//! - 事件（游标、按键、关闭）经通道回传给内核的 `PGBAND`/`PGCURS`。
//!
//! # 线程模型
//!
//! [`WindowDriver::open`] 启动一条独立线程运行 winit 事件循环
//! （`EventLoop` 不可跨线程移动，必须在其运行的线程内构建）；
//! 驱动与循环之间用 `Arc<Mutex<像素缓冲>>` + mpsc 通道通信，
//! `EventLoopProxy` 本身可跨线程，负责从绘图线程唤醒重绘。
//! macOS 要求 GUI 调用在主线程——请勿在非主线程 `open`
//! （Linux/Windows 无此限制）。
//!
//! # 交互语义
//!
//! `poll`/`wait_event` 返回 [`Event::Cursor`]/[`Event::Key`]；
//! 窗口关闭时通道关闭，`wait_event` 返回 `None`，与原版设备
//! 断开时 `PGBAND < 1` 的语义一致。

use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use raw_window_handle::{
    DisplayHandle, HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
    WindowHandle,
};
use winit::event_loop::EventLoopProxy;

use pgpl_core::color::Rgb;
use pgpl_core::frame::Frame;
use pgpl_kern::driver::{Caps, DevError, Driver, Event, Prim, RenderCtx};

/// 页面像素尺寸（与 PNG 驱动一致，窗口固定大小）。
pub const PAGE: (u32, u32) = (850, 680);
/// 页面分辨率（像素/英寸）。
pub const DPI: f32 = 85.0;

/// UI 线程 → 驱动的事件。
enum UiEvent {
    Ready,
    Cursor { x: f32, y: f32 },
    Key(u8),
    Closed,
    Failed(String),
}

/// 驱动 → UI 线程的唤醒消息。
enum Msg {
    Redraw,
    Exit,
}

/// `Raw` 句柄包装。
///
/// softbuffer 0.4 的 `Context`/`Surface` 泛型参数要求实现 `Has*Handle`；
/// 借用包装（`DisplayHandle<'a>`）的生命周期绑定窗口引用，无法存入
/// 结构体。原始句柄由 [`App::window`]（`Arc<Window>`）保证存活，
/// 且 Surface 创建后不再从包装中读取，`borrow_raw` 安全。
#[derive(Clone, Copy)]
struct WrapDisplay(RawDisplayHandle);

impl HasDisplayHandle for WrapDisplay {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, raw_window_handle::HandleError> {
        // 安全性：见类型注释（窗口存活期间原始句柄有效）
        Ok(unsafe { DisplayHandle::borrow_raw(self.0) })
    }
}

#[derive(Clone, Copy)]
struct WrapWindow(RawWindowHandle);

impl HasWindowHandle for WrapWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, raw_window_handle::HandleError> {
        // 安全性：见类型注释（窗口存活期间原始句柄有效）
        Ok(unsafe { WindowHandle::borrow_raw(self.0) })
    }
}

/// 与 UI 线程共享的像素缓冲（0x00RRGGBB）。
struct Shared {
    pixels: Mutex<Vec<u32>>,
    alive: AtomicBool,
}

/// 本地窗口驱动。
pub struct WindowDriver {
    title: String,
    shared: Option<Arc<Shared>>,
    rx: Option<mpsc::Receiver<UiEvent>>,
    proxy: Option<EventLoopProxy<Msg>>,
    ui: Option<std::thread::JoinHandle<()>>,
    fr: Frame,
    inited: bool,
}

impl WindowDriver {
    /// 构造窗口驱动；`title` 为窗口标题（`PGOPEN` 规格里 `/` 前的部分）。
    pub fn new(title: impl Into<String>) -> WindowDriver {
        WindowDriver {
            title: title.into(),
            shared: None,
            rx: None,
            proxy: None,
            ui: None,
            fr: Frame::new(0, 0),
            inited: false,
        }
    }
}

/// UI 线程的 winit 应用骨架。
struct App {
    shared: Arc<Shared>,
    title: String,
    ui_tx: mpsc::Sender<UiEvent>,
    window: Option<Arc<winit::window::Window>>,
    /// softbuffer 对（包装句柄的存活性由 [`App::window`]
    ///（`Arc<Window>`）保证，与 App 同寿）
    gpu: Option<(
        softbuffer::Context<WrapDisplay>,
        softbuffer::Surface<WrapDisplay, WrapWindow>,
    )>,
}

impl winit::application::ApplicationHandler<Msg> for App {
    fn resumed(&mut self, elwt: &winit::event_loop::ActiveEventLoop) {
        let (w, h) = PAGE;
        let attrs = winit::window::WindowAttributes::default()
            .with_title(self.title.clone())
            .with_inner_size(winit::dpi::LogicalSize::new(w as f64, h as f64))
            .with_resizable(false);
        let win = match elwt.create_window(attrs) {
            Ok(x) => Arc::new(x),
            Err(e) => {
                let _ = self.ui_tx.send(UiEvent::Failed(e.to_string()));
                elwt.exit();
                return;
            }
        };
        // softbuffer 0.4 的泛型参数须实现 Has*Handle：取原始句柄后包装
        let dh = win
            .display_handle()
            .map(|h| h.as_raw())
            .map_err(|e| format!("display handle: {e}"));
        let wh = win
            .window_handle()
            .map(|h| h.as_raw())
            .map_err(|e| format!("window handle: {e}"));
        let (dh, wh) = match (dh, wh) {
            (Ok(d), Ok(w)) => (d, w),
            (Err(e), _) | (_, Err(e)) => {
                let _ = self.ui_tx.send(UiEvent::Failed(e));
                elwt.exit();
                return;
            }
        };
        let ctx = match softbuffer::Context::new(WrapDisplay(dh)) {
            Ok(c) => c,
            Err(e) => {
                let _ = self
                    .ui_tx
                    .send(UiEvent::Failed(format!("softbuffer context: {e}")));
                elwt.exit();
                return;
            }
        };
        let surf = match softbuffer::Surface::new(&ctx, WrapWindow(wh)) {
            Ok(s) => s,
            Err(e) => {
                let _ = self
                    .ui_tx
                    .send(UiEvent::Failed(format!("softbuffer surface: {e}")));
                elwt.exit();
                return;
            }
        };
        self.gpu = Some((ctx, surf));
        self.window = Some(win);
        self.shared.alive.store(true, Ordering::SeqCst);
        let _ = self.ui_tx.send(UiEvent::Ready);
    }

    fn user_event(&mut self, elwt: &winit::event_loop::ActiveEventLoop, msg: Msg) {
        match msg {
            Msg::Redraw => {
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            Msg::Exit => elwt.exit(),
        }
    }

    fn window_event(
        &mut self,
        elwt: &winit::event_loop::ActiveEventLoop,
        _id: winit::window::WindowId,
        ev: winit::event::WindowEvent,
    ) {
        match ev {
            winit::event::WindowEvent::RedrawRequested => self.redraw(),
            winit::event::WindowEvent::CloseRequested => {
                self.shared.alive.store(false, Ordering::SeqCst);
                let _ = self.ui_tx.send(UiEvent::Closed);
                elwt.exit();
            }
            winit::event::WindowEvent::CursorMoved { position, .. } => {
                let _ = self.ui_tx.send(UiEvent::Cursor {
                    x: position.x as f32,
                    y: position.y as f32,
                });
            }
            winit::event::WindowEvent::KeyboardInput { event, .. } => {
                // 仅按键（非释放）；非 ASCII 字符传 0（与原版 XWIN 行为一致）
                let key = event
                    .text
                    .as_ref()
                    .and_then(|t| t.chars().next())
                    .map(|c| if c.is_ascii() { c as u8 } else { 0 })
                    .filter(|_| event.state == winit::event::ElementState::Pressed);
                if let Some(b) = key {
                    let _ = self.ui_tx.send(UiEvent::Key(b));
                }
            }
            _ => {}
        }
    }
}

impl App {
    fn redraw(&mut self) {
        let Some((_ctx, surf)) = &mut self.gpu else {
            return;
        };
        let Some(win) = &self.window else { return };
        let size = win.inner_size();
        let (w, h) = (size.width.max(1), size.height.max(1));
        let (pw, ph) = PAGE;
        let (wn, hn) = (NonZeroU32::new(w).unwrap(), NonZeroU32::new(h).unwrap());
        if surf.resize(wn, hn).is_err() {
            return;
        }
        let src = self.shared.pixels.lock().unwrap();
        let mut buf = match surf.buffer_mut() {
            Ok(b) => b,
            Err(_) => return,
        };
        for j in 0..h.min(ph) {
            let rs = j as usize * pw as usize;
            let rd = j as usize * w as usize;
            for i in 0..w.min(pw) {
                buf[rd + i as usize] = src[rs + i as usize];
            }
        }
        let _ = buf.present();
    }
}

impl Driver for WindowDriver {
    fn name(&self) -> &str {
        "XRS"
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
        let shared = Arc::new(Shared {
            pixels: Mutex::new(vec![0; PAGE.0 as usize * PAGE.1 as usize]),
            alive: AtomicBool::new(false),
        });
        let (ui_tx, ui_rx) = mpsc::channel::<UiEvent>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<EventLoopProxy<Msg>, String>>();
        let title = self.title.clone();
        let shared_app = Arc::clone(&shared);

        let handle = std::thread::spawn(move || {
            let el = match winit::event_loop::EventLoop::<Msg>::with_user_event().build() {
                Ok(e) => e,
                Err(e) => {
                    let _ = ready_tx.send(Err(e.to_string()));
                    return;
                }
            };
            let proxy = el.create_proxy();
            if ready_tx.send(Ok(proxy)).is_err() {
                return;
            }
            let app = App {
                shared: shared_app,
                title,
                ui_tx,
                window: None,
                gpu: None,
            };
            let mut app = app;
            let _ = el.run_app(&mut app);
        });

        // 等待事件循环就绪（有界等待，避免无头环境挂死）
        let proxy = match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
            Ok(Ok(p)) => p,
            Ok(Err(e)) => return Err(DevError::Open(e)),
            Err(_) => return Err(DevError::Open("event loop did not start".into())),
        };

        self.shared = Some(shared);
        self.rx = Some(ui_rx);
        self.proxy = Some(proxy);
        self.ui = Some(handle);
        self.fr = Frame::new(PAGE.0, PAGE.1);
        self.inited = false;

        // 等窗口就绪或失败
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut ready = false;
        let rx = self.rx.as_ref().unwrap();
        while std::time::Instant::now() < deadline {
            match rx.try_recv() {
                Ok(UiEvent::Ready) => {
                    ready = true;
                    break;
                }
                Ok(UiEvent::Failed(e)) => {
                    self.teardown();
                    return Err(DevError::Open(e));
                }
                Ok(_) => {}
                Err(_) => {
                    // UI 线程已退出且未发 Ready
                    self.teardown();
                    return Err(DevError::Open("window thread exited during startup".into()));
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if ready {
            // 首帧绘制
            let _ = self.proxy.as_ref().unwrap().send_event(Msg::Redraw);
            Ok(())
        } else {
            self.teardown();
            Err(DevError::Open(
                "window did not become ready (no display?)".into(),
            ))
        }
    }

    fn begin_page(&mut self) -> Result<(), DevError> {
        self.fr.resize(PAGE.0, PAGE.1);
        self.inited = false;
        self.clear_screen(Rgb { r: 0, g: 0, b: 0 });
        Ok(())
    }

    fn submit(&mut self, prims: &[Prim], ctx: &RenderCtx<'_>) {
        if !self.inited {
            self.fr.clear(ctx.bg);
            self.inited = true;
        }
        crate::rasterize::render(&mut self.fr, prims, ctx);
        self.blit();
    }

    fn erase(&mut self) -> Result<(), DevError> {
        self.begin_page()
    }

    fn present(&mut self) -> Result<(), DevError> {
        self.blit();
        Ok(())
    }

    fn close(&mut self) -> Result<(), DevError> {
        self.teardown();
        Ok(())
    }

    fn poll(&mut self) -> Option<Event> {
        self.map_event(self.rx.as_ref()?.try_recv().ok()?)
    }

    fn wait_event(&mut self) -> Option<Event> {
        // 阻塞等待；通道关闭（UI 线程退出）返回 None
        self.map_event(self.rx.as_ref()?.recv().ok()?)
    }

    fn checksum(&self) -> u64 {
        self.fr.checksum()
    }
}

impl WindowDriver {
    fn map_event(&self, e: UiEvent) -> Option<Event> {
        match e {
            UiEvent::Cursor { x, y } => Some(Event::Cursor { x, y }),
            UiEvent::Key(k) => Some(Event::Key(k)),
            UiEvent::Closed => None,
            UiEvent::Failed(_) => None,
            UiEvent::Ready => None,
        }
    }

    /// 把帧缓冲写入共享像素并请求重绘。
    fn blit(&mut self) {
        if let Some(shared) = &self.shared {
            Self::blit_pixels(&shared.pixels, &self.fr);
            self.wake();
        }
    }

    /// 把外部帧写入共享像素并请求重绘（远程展示端复用窗口 UI）。
    pub fn blit_frame(&mut self, fr: &Frame) {
        if let Some(shared) = &self.shared {
            Self::blit_pixels(&shared.pixels, fr);
            self.wake();
        }
    }

    /// RGBA 帧缓冲 → 0x00RRGGBB 共享像素。
    fn blit_pixels(px: &Mutex<Vec<u32>>, fr: &Frame) {
        let mut p = px.lock().unwrap();
        let (w, h) = (fr.width as usize, fr.height as usize);
        if p.len() != w * h {
            p.resize(w * h, 0);
        }
        for (dst, src) in p.iter_mut().zip(fr.pixels.chunks_exact(4)) {
            *dst = ((src[0] as u32) << 16) | ((src[1] as u32) << 8) | src[2] as u32;
        }
    }

    /// 用纯色清空共享像素（背景色）。
    fn clear_screen(&mut self, color: Rgb) {
        if let Some(shared) = &self.shared {
            let v = ((color.r as u32) << 16) | ((color.g as u32) << 8) | color.b as u32;
            let mut px = shared.pixels.lock().unwrap();
            px.fill(v);
            drop(px);
            self.wake();
        }
    }

    fn wake(&self) {
        if let Some(p) = &self.proxy {
            let _ = p.send_event(Msg::Redraw);
        }
    }

    fn teardown(&mut self) {
        if let Some(p) = self.proxy.take() {
            let _ = p.send_event(Msg::Exit);
        }
        if let Some(h) = self.ui.take() {
            let _ = h.join();
        }
        self.shared = None;
        self.rx = None;
    }
}
