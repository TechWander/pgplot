//! 本地展示端可执行文件（feature `viewer`）。
//!
//! 用法：
//!
//! ```text
//! pgplot-viewer [监听地址] [--png 输出.png] [--headless]
//! ```
//!
//! 监听地址缺省 `tcp:7777`；也可以是 `unix:/tmp/pgplot.sock`。
//! 远端通过 SSH 隧道接入：
//!
//! ```text
//! 本地:  pgplot-viewer tcp:7777
//! 隧道:  ssh -L 7777:localhost:7777 remote-host
//! 远端:  PGOPEN("localhost:7777/RMT")
//! ```
//!
//! `--headless` 不开窗口（纯收集/落盘，CI 与调试用）；`--png` 在每次
//! `Present` 时覆盖写出当前页（无窗模式的主要观察途径）。

use pgpl_remote::viewer::{run_viewer, ViewerConfig, ViewerShared};
use std::sync::Arc;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut cfg = ViewerConfig::default();
    let mut headless = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--png" => match args.next() {
                Some(p) => cfg.png_out = Some(p.into()),
                None => {
                    eprintln!("--png 需要路径参数");
                    std::process::exit(2);
                }
            },
            "--headless" => headless = true,
            "--help" | "-h" => {
                println!(
                    "用法: pgplot-viewer [tcp:端口 | unix:路径] [--png 输出.png] [--headless]"
                );
                return;
            }
            _ => cfg.listen = a,
        }
    }
    if headless {
        cfg.window = false;
    }

    eprintln!(
        "pgplot-viewer 监听 {} (窗口: {})",
        cfg.listen,
        cfg.window && !headless
    );
    let shared = Arc::new(ViewerShared::default());
    if let Err(e) = run_viewer(&cfg, Some(Arc::clone(&shared))) {
        eprintln!("展示端错误: {e}");
        std::process::exit(1);
    }
}
