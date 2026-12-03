//! pgplot-rs 性能基准（自包含，无第三方依赖）。
//!
//! 分两类度量，产物写入 `/dev/null`（POSIX）以隔离磁盘：
//!   1. **光栅化吞吐**：常驻设备、`bbuf/ebuf` 只提交不编码，度量纯绘图管线
//!      （坐标变换 + 图元生成 + 光栅化），单位 points/marks/cells/px 每秒；
//!   2. **整图延迟**：完整 `open → 绘图 → close`（含一次 PNG 编码），度量
//!      “画一张图落盘”的真实耗时。
//!
//! 对照原版 PGPLOT 的结论见 docs/PERFORMANCE.md。
//!
//! 运行（务必 Release）：
//! ```sh
//! cargo run -p pgpl --release --example bench
//! ```

use std::f64::consts::TAU;
use std::time::Instant;

use pgpl::Plot;

/// 输出落点：POSIX 下写 /dev/null，其余退化为临时目录。
fn sink() -> String {
    if cfg!(windows) {
        format!("{}/pgpl_bench_null", std::env::temp_dir().display())
    } else {
        "/dev/null".to_string()
    }
}

/// 光栅化吞吐：常驻设备，env 建立坐标系（不计入），随后 `iters` 次
/// “bbuf → draw → ebuf（仅 submit 光栅化，不 PNG 编码）”。
fn raster(label: &str, unit: &str, iters: usize, per: f64, mut draw: impl FnMut(&mut Plot)) {
    let spec = format!("{}/PNG", sink());
    let mut pg = pgpl::open(&spec).expect("open");
    pg.env(0.0, 1.0, 0.0, 1.0, 0, 0);
    let t = Instant::now();
    for _ in 0..iters {
        pg.buffer_on();
        draw(&mut pg);
        pg.buffer_off();
    }
    let dt = t.elapsed().as_secs_f64();
    println!(
        "{label:<20} {iters:>5}x  {:>8.3} ms/op  {:>13.0} {unit}/s",
        dt / iters as f64 * 1e3,
        per * iters as f64 / dt
    );
    let _ = pg.close();
}

/// 整图延迟：`reps` 次完整 open → workload → close（含 PNG 编码）。
fn chart(label: &str, reps: usize, workload: impl Fn(&mut Plot)) {
    let spec = format!("{}/PNG", sink());
    // 预热。
    {
        let mut pg = pgpl::open(&spec).expect("open");
        workload(&mut pg);
        let _ = pg.close();
    }
    let t = Instant::now();
    for _ in 0..reps {
        let mut pg = pgpl::open(&spec).expect("open");
        workload(&mut pg);
        let _ = pg.close();
    }
    let ms = t.elapsed().as_secs_f64() / reps as f64 * 1e3;
    println!("{label:<20} {reps:>5}x  {:>8.2} ms/chart", ms);
}

/// fract 哈希散点（[0,1)），避免整型溢出。
fn hash(i: usize, salt: f64) -> f64 {
    let v = ((i as f64) * salt).sin() * 43758.5453;
    v - v.floor()
}

fn main() {
    println!(
        "pgplot-rs 性能基准  (release, {} cores, sink={})",
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        sink()
    );
    println!("{}", "-".repeat(60));
    println!("── 光栅化吞吐（仅绘图管线，不含 PNG 编码）──");

    // 折线 10k 点。
    {
        let n = 10_000usize;
        let xs: Vec<f64> = (0..n).map(|i| i as f64 / n as f64).collect();
        let ys: Vec<f64> = xs.iter().map(|x| 0.5 + 0.45 * (x * 40.0).sin()).collect();
        raster("line 10k", "pts", 200, n as f64, |pg| {
            pg.plot(&xs, &ys, 'A', false)
        });
    }

    // 折线 100k 点（100 段）。
    {
        let seg = 1_000usize;
        let xs: Vec<f64> = (0..seg).map(|i| i as f64 / seg as f64).collect();
        let ys: Vec<f64> = xs.iter().map(|x| 0.5 + 0.45 * (x * 40.0).sin()).collect();
        raster("line 100k", "pts", 30, 100_000.0, |pg| {
            for _ in 0..100 {
                pg.plot(&xs, &ys, 'A', false);
            }
        });
    }

    // 散点 50k 标记。
    {
        let n = 50_000usize;
        let xs: Vec<f64> = (0..n).map(|i| hash(i, 12.9898)).collect();
        let ys: Vec<f64> = (0..n).map(|i| hash(i, 78.233)).collect();
        raster("scatter 50k", "marks", 50, n as f64, |pg| {
            pg.pt(&xs, &ys, 1)
        });
    }

    // 等值线 256×256，10 层。
    {
        let g = 256i32;
        let mut a = vec![0.0f32; (g * g) as usize];
        for j in 0..g {
            for i in 0..g {
                let x = i as f32 / g as f32;
                let y = j as f32 / g as f32;
                a[(j * g + i) as usize] = (8.0 * x).sin() * (8.0 * y).cos();
            }
        }
        let levels: Vec<f32> = (0..10).map(|k| -1.0 + k as f32 * 0.22).collect();
        let tr = [
            0.0f64,
            1.0 / (g - 1) as f64,
            0.0,
            0.0,
            0.0,
            1.0 / (g - 1) as f64,
        ];
        raster("contour 256²", "cells", 30, (g * g) as f64, |pg| {
            pg.cont(&a, g, g, 1, g, 1, g, &levels, levels.len() as i32, &tr);
        });
    }

    // 灰度图像 512×512。
    {
        let g = 512i32;
        let mut a = vec![0.0f32; (g * g) as usize];
        for j in 0..g {
            for i in 0..g {
                a[(j * g + i) as usize] = ((i + j) % 255) as f32;
            }
        }
        let tr = [
            0.0f64,
            1.0 / (g - 1) as f64,
            0.0,
            0.0,
            0.0,
            1.0 / (g - 1) as f64,
        ];
        raster("gray 512²", "px", 50, (g * g) as f64, |pg| {
            pg.gray(&a, g, g, 1, g, 1, g, 1.0, 0.0, &tr);
        });
    }

    println!("{}", "-".repeat(60));
    println!("── 整图延迟（含一次 PNG 编码，850×680）──");

    // 简单折线图。
    {
        let n = 2_000usize;
        let xs: Vec<f64> = (0..n).map(|i| i as f64 * TAU / n as f64).collect();
        let ys: Vec<f64> = xs.iter().map(|x| x.sin()).collect();
        chart("line chart", 40, |pg| {
            pg.env(0.0, TAU, -1.2, 1.2, 0, 0);
            pg.plot(&xs, &ys, 'A', false);
        });
    }

    // 4 面板综合图。
    {
        let g = 64i32;
        let mut a = vec![0.0f32; (g * g) as usize];
        for j in 0..g {
            for i in 0..g {
                let x = i as f32 / g as f32;
                let y = j as f32 / g as f32;
                a[(j * g + i) as usize] = (6.0 * x).sin() * (4.0 * y).cos();
            }
        }
        let tr = [
            0.0f64,
            1.0 / (g - 1) as f64,
            0.0,
            0.0,
            0.0,
            1.0 / (g - 1) as f64,
        ];
        let levels: Vec<f32> = (0..9).map(|k| -1.0 + k as f32 * 0.25).collect();
        let n = 2_000usize;
        let xs: Vec<f64> = (0..n).map(|i| i as f64 * TAU / n as f64).collect();
        let ys: Vec<f64> = xs.iter().map(|x| x.sin()).collect();
        chart("4-panel chart", 30, |pg| {
            pg.subp(2, 2);
            pg.env(0.0, TAU, -1.2, 1.2, 0, 0);
            pg.plot(&xs, &ys, 'A', false);
            pg.env(0.0, 1.0, 0.0, 1.0, 0, 0);
            pg.cont(&a, g, g, 1, g, 1, g, &levels, levels.len() as i32, &tr);
            pg.env(0.0, 1.0, 0.0, 1.0, 0, 0);
            pg.gray(&a, g, g, 1, g, 1, g, 1.0, 0.0, &tr);
            pg.env(0.0, 1.0, 0.0, 1.0, 0, 0);
            pg.pt(&xs[..500], &ys[..500], 1);
        });
    }

    println!("{}", "-".repeat(60));
    println!("说明：数值随 CPU/负载浮动；对照原版 PGPLOT 见 docs/PERFORMANCE.md。");
}
