//! 多后端输出示例：把同一幅图分别写成 PNG / SVG / PostScript。
//!
//! 演示 pgplot-rs 的驱动抽象——绘图代码完全相同,只有设备规格串后缀不同:
//! `/PNG`(光栅)、`/SVG`(矢量)、`/PS`(矢量硬拷贝)。
//!
//! 运行：
//! ```sh
//! cargo run -p pgpl --release --example formats -- /tmp/pgpl_formats
//! ```

use std::f64::consts::TAU;

/// 画同一幅“正弦 + 散点 + 标注”图到给定设备规格串。
fn draw(spec: &str) {
    pgpl::plot(spec, |pg| {
        pg.env(0.0, TAU, -1.3, 1.3, 0, 0);

        let m = 200usize;
        let xs: Vec<f64> = (0..=m).map(|i| i as f64 * TAU / m as f64).collect();
        let ys: Vec<f64> = xs.iter().map(|x| x.sin()).collect();

        pg.slw(3);
        pg.sci(2);
        pg.plot(&xs, &ys, 'A', false);

        // 稀疏散点(伪随机 LCG,跨平台可复现)
        let mut seed: u32 = 12345;
        let mut rnd = move || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            ((seed >> 8) & 0xFFFF) as f64 / 65535.0
        };
        let n = 24usize;
        let px: Vec<f64> = (0..n).map(|_| rnd() * TAU).collect();
        let py: Vec<f64> = (0..n).map(|_| (rnd() * 2.0 - 1.0) * 0.9).collect();
        pg.sci(4);
        pg.pt(&px, &py, 2);

        pg.sci(7);
        pg.ptxt(std::f64::consts::PI, 1.05, 0.0, 0.5, "y = sin(x)");
        pg.set_labels("x", "y", "pgplot-rs");
    })
    .expect("绘图失败");
}

fn main() {
    let base = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/pgpl_formats".into());
    draw(&format!("{base}.png/PNG"));
    draw(&format!("{base}.svg/SVG"));
    draw(&format!("{base}.ps/PS"));
    println!("已输出 {base}.{{png,svg,ps}}");
}
