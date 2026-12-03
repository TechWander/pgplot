//! 本地展示端：监听 TCP / Unix socket，接收图元流并在本地渲染。
//!
//! 渲染复用 [`pgpl_drivers::rasterize`]（与 PNG/窗口驱动同一套光栅
//! 后端），显示复用窗口驱动（feature `viewer`，winit + softbuffer 纯
//! CPU blit，不依赖 X11 扩展）；无显示环境时可退化为"帧收集 + PNG
//! 落盘"，便于无头校验与测试。
//!
//! 页面状态机与窗口驱动同构：`BeginPage`/`Erase` 只置"待清屏"标记，
//! 收到首个 `Prims`（携带背景色）时才清屏，避免背景色不确定的问题。

use std::io;
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use pgpl_core::color::ColorMap;
use pgpl_core::frame::Frame;
#[cfg(feature = "viewer")]
use pgpl_kern::driver::Driver;
use pgpl_kern::driver::{Prim, RenderCtx};

use crate::driver::Stream;
#[cfg(feature = "viewer")]
use crate::proto::ToRemote;
use crate::proto::{self, ToViewer};

/// 展示端配置。
pub struct ViewerConfig {
    /// 监听地址：`"tcp:7777"` 或 `"unix:/tmp/pgplot.sock"`。
    pub listen: String,
    /// 尝试打开本地窗口显示（feature `viewer`；打开失败自动退化为
    /// 无窗模式，不报错）。
    pub window: bool,
    /// 每次 `Present` 覆盖写出的 PNG 路径（无窗调试/测试用）。
    pub png_out: Option<std::path::PathBuf>,
}

impl Default for ViewerConfig {
    fn default() -> ViewerConfig {
        ViewerConfig {
            listen: "tcp:7777".into(),
            #[cfg(feature = "viewer")]
            window: true,
            #[cfg(not(feature = "viewer"))]
            window: false,
            png_out: None,
        }
    }
}

/// 展示端运行状态（无窗模式供调用方校验帧内容）。
#[derive(Default)]
pub struct ViewerShared {
    /// 最近一次 `Present` 的帧。
    pub last_frame: Mutex<Option<Frame>>,
    /// 已显示页数。
    pub pages: AtomicUsize,
}

/// 监听器抽象。
enum Listener {
    Tcp(TcpListener),
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixListener),
}

/// 按规格串建立监听。
fn listen(spec: &str) -> io::Result<Listener> {
    if let Some(port) = spec.strip_prefix("tcp:") {
        return Ok(Listener::Tcp(TcpListener::bind(format!("0.0.0.0:{port}"))?));
    }
    if let Some(path) = spec.strip_prefix("unix:") {
        #[cfg(unix)]
        {
            let _ = std::fs::remove_file(path);
            Ok(Listener::Unix(std::os::unix::net::UnixListener::bind(
                path,
            )?))
        }
        #[cfg(not(unix))]
        {
            let _ = path;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "unix socket 仅在 unix 平台可用",
            ))
        }
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("bad listen spec: {spec}"),
        ))
    }
}

impl Listener {
    fn accept(&self) -> io::Result<Box<dyn Stream + Send>> {
        match self {
            Listener::Tcp(l) => Ok(Box::new(l.accept()?.0)),
            #[cfg(unix)]
            Listener::Unix(l) => Ok(Box::new(l.accept()?.0)),
        }
    }
}

/// 持续服务：逐个处理到来的连接（串行；绘图客户端通常同时只有一个）。
pub fn run_viewer(cfg: &ViewerConfig, shared: Option<Arc<ViewerShared>>) -> io::Result<()> {
    let l = listen(&cfg.listen)?;
    loop {
        let st = l.accept()?;
        let _ = handle_conn(st, cfg, shared.as_ref());
    }
}

/// 服务单个连接后返回（测试/单页工具用）。
pub fn run_viewer_once(cfg: &ViewerConfig, shared: Option<Arc<ViewerShared>>) -> io::Result<()> {
    let l = listen(&cfg.listen)?;
    let st = l.accept()?;
    handle_conn(st, cfg, shared.as_ref())
}

/// 处理一条连接：收消息、光栅化、展示、回传事件。
fn handle_conn(
    st: Box<dyn Stream + Send>,
    cfg: &ViewerConfig,
    shared: Option<&Arc<ViewerShared>>,
) -> io::Result<()> {
    let mut r = st.try_clone()?;
    #[cfg(feature = "viewer")]
    let mut w = st;
    #[cfg(not(feature = "viewer"))]
    let _w = st;

    // 窗口（feature viewer + 配置允许 + 打开成功）；失败退化为无窗
    #[cfg(feature = "viewer")]
    let mut win: Option<pgpl_drivers::window::WindowDriver> = if cfg.window {
        let mut d = pgpl_drivers::window::WindowDriver::new("PGPLOT viewer");
        match d.open() {
            Ok(()) => Some(d),
            Err(_) => None,
        }
    } else {
        None
    };

    let mut fr = Frame::new(1, 1);
    let mut pending_clear = true;
    let mut presented = 0usize;

    loop {
        // 1) 回传窗口交互事件（展示端是唯一事件源）
        #[cfg(feature = "viewer")]
        if let Some(d) = win.as_mut() {
            while let Some(ev) = d.poll() {
                let msg = match ev {
                    pgpl_kern::driver::Event::Cursor { x, y } => ToRemote::Cursor { x, y },
                    pgpl_kern::driver::Event::Key(k) => ToRemote::Key(k),
                };
                let (ty, payload) = proto::enc_to_remote(&msg);
                proto::write_frame(&mut w, ty, &payload)?;
            }
        }

        // 2) 收远端消息
        let Some((ty, payload)) = proto::read_frame_opt(&mut r)? else {
            return Ok(()); // 远端断开
        };
        match proto::dec_to_viewer(ty, &payload)? {
            ToViewer::Open { w: pw, h: ph, .. } => {
                fr = Frame::new(pw.max(1), ph.max(1));
                pending_clear = true;
            }
            ToViewer::BeginPage => pending_clear = true,
            ToViewer::Erase => pending_clear = true,
            ToViewer::Prims {
                bg,
                page_h,
                cmap,
                prims,
            } => {
                if pending_clear {
                    fr.clear(bg);
                    pending_clear = false;
                }
                let map = ColorMap::from_table(&cmap);
                let ctx = RenderCtx {
                    colors: &map,
                    bg,
                    page_h,
                };
                render_prims(&mut fr, &prims, &ctx);
            }
            ToViewer::Present => {
                presented += 1;
                // 窗口显示；同时无窗记录与 PNG 落盘均可叠加（调试用）
                #[cfg(feature = "viewer")]
                if let Some(d) = win.as_mut() {
                    d.blit_frame(&fr);
                }
                if let Some(sh) = shared {
                    *sh.last_frame.lock().unwrap() = Some(fr.clone());
                    sh.pages.store(presented, Ordering::SeqCst);
                }
                if let Some(p) = &cfg.png_out {
                    let _ = std::fs::write(p, pgpl_core::png::encode_frame(&fr));
                }
            }
            ToViewer::EndPage => {}
            ToViewer::Close => return Ok(()),
        }
    }
}

fn render_prims(fr: &mut Frame, prims: &[Prim], ctx: &RenderCtx<'_>) {
    pgpl_drivers::rasterize::render(fr, prims, ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use pgpl_core::color::Rgb;
    use pgpl_core::geom::Pt;
    use pgpl_core::raster;
    use pgpl_kern::driver::Driver;
    use std::io::Write;
    use std::time::Duration;

    use crate::driver::connect;
    use crate::driver::RemoteDriver;

    /// 在后台线程起单次展示端，返回监听地址。
    ///
    /// socket 路径带原子序号：测试并行运行时互不冲突。
    fn spawn_headless(
        path_png: Option<&std::path::Path>,
    ) -> (
        String,
        Arc<ViewerShared>,
        std::thread::JoinHandle<io::Result<()>>,
    ) {
        static SEQ: AtomicUsize = AtomicUsize::new(0);
        let seq = SEQ.fetch_add(1, Ordering::SeqCst);
        let tmp = std::env::temp_dir().join(format!("pgpl-viewer-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let sock = tmp.join(format!("v-{seq}.sock"));
        let _ = std::fs::remove_file(&sock);
        let shared = Arc::new(ViewerShared::default());
        let cfg = ViewerConfig {
            listen: format!("unix:{}", sock.display()),
            window: false,
            png_out: path_png.map(|p| p.to_path_buf()),
        };
        let sh2 = Arc::clone(&shared);
        let h = std::thread::spawn(move || run_viewer_once(&cfg, Some(sh2)));
        // 等监听就绪
        for _ in 0..100 {
            if sock.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(sock.exists(), "展示端应已开始监听");
        (format!("unix:{}", sock.display()), shared, h)
    }

    #[test]
    fn remote_driver_renders_on_viewer() {
        let png = std::env::temp_dir().join("pgpl-viewer-test-present.png");
        let _ = std::fs::remove_file(&png);
        let (addr, shared, h) = spawn_headless(Some(&png));

        let mut d = RemoteDriver::new(&addr);
        d.open().unwrap();
        d.begin_page().unwrap();
        // 一条对角线（白）+ 一个填充块（红）
        d.submit(
            &[
                Prim::Stroke {
                    pts: vec![Pt::new(10.0, 10.0), Pt::new(840.0, 670.0)],
                    width: 2.0,
                    style: pgpl_kern::driver::LineStyle::Solid,
                    color: 1,
                },
                Prim::Fill {
                    rings: vec![vec![
                        Pt::new(100.0, 100.0),
                        Pt::new(300.0, 100.0),
                        Pt::new(300.0, 250.0),
                        Pt::new(100.0, 250.0),
                    ]],
                    color: 2,
                    style: pgpl_kern::driver::FillStyle::Solid,
                    width: 1.0,
                    hatch: (0.0, 0.0, 0.0),
                },
            ],
            &RenderCtx {
                colors: &{ pgpl_core::color::ColorMap::standard(16) },
                bg: Rgb::new(0, 0, 0),
                page_h: 680.0,
            },
        );
        d.present().unwrap();
        d.end_page().unwrap();
        d.close().unwrap();

        h.join().unwrap().unwrap();
        let fr = shared
            .last_frame
            .lock()
            .unwrap()
            .clone()
            .expect("应收到 Present 帧");
        assert_eq!((fr.width, fr.height), (850, 680), "页面尺寸应来自 Open");
        assert!(
            fr.count_non_background(Rgb::new(0, 0, 0)) > 1000,
            "图元应落地"
        );
        assert!(png.exists(), "PNG 应已写出");
        let bytes = std::fs::read(&png).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG 魔数");
        let _ = std::fs::remove_file(&png);
    }

    #[test]
    fn viewer_reports_events_back() {
        // 无窗模式没有事件源：验证连接存活与 close 路径（wait_event
        // 在连接断开后返回 None 的语义在 remote_driver 集成测试覆盖）。
        let (addr, _shared, h) = spawn_headless(None);
        let mut d = RemoteDriver::new(&addr);
        d.open().unwrap();
        d.begin_page().unwrap();
        d.present().unwrap();
        d.close().unwrap();
        h.join().unwrap().unwrap();
    }

    /// 展示端光栅化与窗口驱动同构：清屏语义由首个 Prims 的背景色驱动。
    #[test]
    fn pending_clear_uses_first_prims_bg() {
        let tmp = std::env::temp_dir().join(format!("pgpl-viewer-clear-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let sock = tmp.join("c.sock");
        let _ = std::fs::remove_file(&sock);
        let shared = Arc::new(ViewerShared::default());
        let cfg = ViewerConfig {
            listen: format!("unix:{}", sock.display()),
            window: false,
            png_out: None,
        };
        let sh2 = Arc::clone(&shared);
        let h = std::thread::spawn(move || run_viewer_once(&cfg, Some(sh2)));
        for _ in 0..100 {
            if sock.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        // 手工按协议顺序发帧（模拟内核：BeginPage → Prims(背景=深灰)）
        let mut st = connect(&format!("unix:{}", sock.display())).unwrap();
        let send = |st: &mut Box<dyn Stream + Send>, m: &ToViewer| {
            let (ty, p) = proto::enc_to_viewer(m);
            proto::write_frame(st, ty, &p).unwrap();
        };
        send(
            &mut st,
            &ToViewer::Open {
                w: 32,
                h: 32,
                dpix: 85.0,
                dpiy: 85.0,
            },
        );
        send(&mut st, &ToViewer::BeginPage);
        send(
            &mut st,
            &ToViewer::Prims {
                bg: Rgb::new(40, 40, 40),
                page_h: 32.0,
                cmap: pgpl_core::color::ColorMap::standard(16)
                    .table_rgb()
                    .to_vec(),
                prims: vec![],
            },
        );
        send(&mut st, &ToViewer::Present);
        send(&mut st, &ToViewer::Close);
        drop(st);
        h.join().unwrap().unwrap();

        let fr = shared.last_frame.lock().unwrap().clone().unwrap();
        assert_eq!(
            fr.get(5, 5),
            Rgb::new(40, 40, 40),
            "整页应是背景色 40,40,40"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 帧分片到达：把一个 Prims 帧按字节切开多次发送，展示端仍应
    /// 正确重组（TCP 半包的常规情形）。
    #[test]
    fn fragmented_frames_reassemble() {
        let tmp = std::env::temp_dir().join(format!("pgpl-viewer-frag-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let sock = tmp.join("f.sock");
        let _ = std::fs::remove_file(&sock);
        let shared = Arc::new(ViewerShared::default());
        let cfg = ViewerConfig {
            listen: format!("unix:{}", sock.display()),
            window: false,
            png_out: None,
        };
        let sh2 = Arc::clone(&shared);
        let h = std::thread::spawn(move || run_viewer_once(&cfg, Some(sh2)));
        for _ in 0..100 {
            if sock.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        let mut st = connect(&format!("unix:{}", sock.display())).unwrap();
        let prims = vec![Prim::Stroke {
            pts: vec![Pt::new(2.0, 2.0), Pt::new(30.0, 30.0)],
            width: 1.5,
            style: pgpl_kern::driver::LineStyle::Solid,
            color: 1,
        }];
        let msg = ToViewer::Prims {
            bg: Rgb::new(0, 0, 0),
            page_h: 32.0,
            cmap: pgpl_core::color::ColorMap::standard(16)
                .table_rgb()
                .to_vec(),
            prims,
        };
        let (ty, p) = proto::enc_to_viewer(&msg);
        let mut all = Vec::new();
        // Open
        let (ty0, p0) = proto::enc_to_viewer(&ToViewer::Open {
            w: 32,
            h: 32,
            dpix: 85.0,
            dpiy: 85.0,
        });
        proto::write_frame(&mut all, ty0, &p0).unwrap();
        // Prims（原始帧字节）
        all.push(ty);
        all.extend_from_slice(&(p.len() as u32).to_le_bytes());
        all.extend_from_slice(&p);
        // Present + Close
        let (ty4, p4) = proto::enc_to_viewer(&ToViewer::Present);
        proto::write_frame(&mut all, ty4, &p4).unwrap();
        let (ty7, p7) = proto::enc_to_viewer(&ToViewer::Close);
        proto::write_frame(&mut all, ty7, &p7).unwrap();
        // 每次只写 3 字节，模拟 TCP 分片
        for c in all.chunks(3) {
            st.write_all(c).unwrap();
            st.flush().unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(st);
        h.join().unwrap().unwrap();

        let fr = shared.last_frame.lock().unwrap().clone().unwrap();
        // 白线应落地（点 (30,30) 附近为白）
        assert!(
            fr.count_non_background(Rgb::new(0, 0, 0)) > 0,
            "分片重组后图元应落地"
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// 光栅化结果与窗口驱动一致性冒烟：同图元同上下文，展示端帧与
    /// 直接光栅化的帧一致。
    #[test]
    fn raster_matches_direct() {
        let cmap = ColorMap::standard(16);
        let ctx = RenderCtx {
            colors: &cmap,
            bg: Rgb::new(0, 0, 0),
            page_h: 100.0,
        };
        let prims = vec![Prim::Fill {
            rings: vec![vec![
                Pt::new(20.0, 20.0),
                Pt::new(80.0, 20.0),
                Pt::new(80.0, 80.0),
                Pt::new(20.0, 80.0),
            ]],
            color: 2,
            style: pgpl_kern::driver::FillStyle::Solid,
            width: 1.0,
            hatch: (0.0, 0.0, 0.0),
        }];
        let mut a = Frame::new(100, 100);
        render_prims(&mut a, &prims, &ctx);
        let mut b = Frame::new(100, 100);
        raster::fill_shapes(
            &mut b,
            &[vec![
                Pt::new(20.0, 20.0),
                Pt::new(80.0, 20.0),
                Pt::new(80.0, 80.0),
                Pt::new(20.0, 80.0),
            ]],
            cmap.get(2),
        );
        assert_eq!(a.pixels, b.pixels);
    }
}
