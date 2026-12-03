//! pgplot-rs 原生 Rust demo —— 通过 [`pgpl`] 门面画一张 2×2 面板图。
//!
//! 演示 PGPLOT 的核心能力：坐标框 / 折线 / 散点符号 / 转义文本 /
//! 坐标轴标签 / 等值线 / 灰度图像，产物落地为 PNG。
//!
//! 运行：
//! ```sh
//! cargo run -p pgpl --release --example demo -- /tmp/pgpl_demo.png
//! python3 tools/verify_png.py /tmp/pgpl_demo.png
//! ```

/// 把 [i,j]∈[1,n]² 的数组映射到世界坐标 [0,1]² 的 PGCONT/PGGRAY 变换矩阵。
/// 约定：x = tr[0] + tr[1]*i + tr[2]*j，y = tr[3] + tr[4]*i + tr[5]*j。
use std::f64::consts::{PI, TAU};

fn unit_tr(n: i32) -> [f64; 6] {
    let s = 1.0 / (n - 1) as f64;
    [-s, s, 0.0, -s, 0.0, s]
}

/// 平滑测试场：sin/cos 乘积，供等值线与灰度图共用。
fn field(n: i32) -> Vec<f32> {
    let mut a = vec![0.0f32; (n * n) as usize];
    for j in 0..n {
        for i in 0..n {
            let x = i as f32 / (n - 1) as f32;
            let y = j as f32 / (n - 1) as f32;
            a[(j * n + i) as usize] =
                (6.0 * std::f32::consts::PI * x).sin() * (4.0 * std::f32::consts::PI * y).cos();
        }
    }
    a
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/pgpl_demo.png".into());
    let spec = format!("{out}/PNG");

    let n = 40i32; // 网格维度（等值线 / 灰度图）
    let grid = field(n);
    let tr = unit_tr(n);
    let levels: Vec<f32> = (-4..=4).map(|k| k as f32 * 0.25).collect();

    pgpl::plot(&spec, |pg| {
        // 2 列 × 2 行子面板。subp 后计数器停在末格，因此接下来 4 次
        // env()（内部 PGPAGE 自动推进）依次填满 TL→TR→BL→BR，同属一页。
        pg.subp(2, 2);

        // ---- 面板 TL：正弦 / 余弦 + 稀疏散点 + 轴标签 --------------------
        pg.env(0.0, TAU, -1.2, 1.2, 0, 0);
        let m = 240usize;
        let xs: Vec<f64> = (0..=m).map(|i| i as f64 * TAU / m as f64).collect();
        let ys: Vec<f64> = xs.iter().map(|x| x.sin()).collect();
        let yc: Vec<f64> = xs.iter().map(|x| x.cos()).collect();
        pg.slw(2);
        pg.sci(2); // 绿：sin
        pg.plot(&xs, &ys, 'A', false);
        pg.slw(1);
        pg.sci(3); // 红：cos（虚线由样式控制，这里直接叠加）
        pg.plot(&xs, &yc, 'A', false);
        // 每 20 点一个方框符号
        let mxs: Vec<f64> = xs.iter().step_by(20).copied().collect();
        let mys: Vec<f64> = ys.iter().step_by(20).copied().collect();
        pg.sci(4);
        pg.pt(&mxs, &mys, 1);
        pg.sci(1);
        pg.set_labels("\\gq\\gr (rad)", "sin \\gq, cos \\gq", "Rust \\fIdemo");
        pg.draw_labels();
        pg.ptxt(PI, 1.05, 0.0, 0.5, "\\fIpgplot\\fr in pure Rust");

        // ---- 面板 TR：等值线 --------------------------------------------
        pg.env(0.0, 1.0, 0.0, 1.0, 0, 0);
        pg.sci(1);
        pg.cont(&grid, n, n, 1, n, 1, n, &levels, levels.len() as i32, &tr);
        pg.ptxt(0.5, 1.02, 0.0, 0.5, "Contour \\fm\\fu\\fm\\sd");

        // ---- 面板 BL：灰度图像 + 叠加零等值线 ---------------------------
        pg.env(0.0, 1.0, 0.0, 1.0, 0, 0);
        pg.gray(&grid, n, n, 1, n, 1, n, 1.0, 0.0, &tr);
        pg.sci(2);
        let zero: [f32; 1] = [0.0];
        pg.cont(&grid, n, n, 1, n, 1, n, &zero, 1, &tr);
        pg.sci(1);

        // ---- 面板 BR：伪随机散点簇（演示 scatter）-----------------------
        pg.env(-3.0, 3.0, -3.0, 3.0, 0, 0);
        // 简单可复现的伪随机（不引入 rand 依赖）
        let mut seed: u32 = 12345;
        let mut rnd = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 8) as f64 / 8_388_608.0 - 1.0
        };
        let pts: Vec<(f64, f64)> = (0..400).map(|_| (rnd() * 2.5, rnd() * 2.5)).collect();
        let pxs: Vec<f64> = pts.iter().map(|p| p.0).collect();
        let pys: Vec<f64> = pts.iter().map(|p| p.1).collect();
        pg.sci(6);
        pg.pt(&pxs, &pys, -1); // -1：填充圆
        pg.sci(1);
    })
    .expect("pgpl::plot 失败");

    // 校验产物。
    let bytes = std::fs::read(&out).expect("缺少 PNG 产物");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "非法 PNG 签名");
    println!(
        "demo: 写出 {} ({} bytes) —— 正弦/散点/等值线/灰度 四面板",
        out,
        bytes.len()
    );
}
