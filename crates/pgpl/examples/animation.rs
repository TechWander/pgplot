//! 动画示例：逐帧渲染“行进中的波”，产出 PNG 帧序列，供 ffmpeg/PIL 合成 GIF。
//!
//! 演示 pgplot-rs 的动画能力：每一帧都走完整的 `env → 绘图 → 落盘` 管线
//! （与静态图同一渲染引擎），帧与帧之间相位连续，可无缝循环。
//!
//! 运行：
//! ```sh
//! cargo run -p pgpl --release --example animation -- /tmp/pgpl_anim
//! # 合成 GIF（缩放 + 调色板优化，无缝循环）
//! ffmpeg -y -framerate 24 -start_number 0 -i /tmp/pgpl_anim/frame_%03d.png \
//!   -vf "scale=520:-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse" \
//!   -loop 0 /tmp/pgpl_anim.gif
//! ```

use std::f64::consts::TAU;

fn main() {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/pgpl_anim".into());
    std::fs::create_dir_all(&dir).expect("创建帧输出目录失败");

    let frames = 48u32; // 恰好一个整周期 → 首尾相位连续，无缝循环
    let n = 400usize; // 每条波的采样点数
    let xs: Vec<f64> = (0..=n).map(|i| i as f64 * TAU / n as f64).collect();

    let t0 = std::time::Instant::now();
    for f in 0..frames {
        let phase = f as f64 * TAU / frames as f64;
        let spec = format!("{dir}/frame_{f:03}.png/PNG");

        // 主波 y=sin(x-φ)，二次谐波 y=0.55·sin(2(x-φ))
        let y1: Vec<f64> = xs.iter().map(|x| (x - phase).sin()).collect();
        let y2: Vec<f64> = xs
            .iter()
            .map(|x| 0.55 * (2.0 * (x - phase)).sin())
            .collect();

        pgpl::plot(&spec, |pg| {
            pg.env(0.0, TAU, -1.35, 1.35, 0, 0);
            pg.set_labels("x", "y", "Traveling waves");

            // 主波：绿色，较粗
            pg.slw(3);
            pg.sci(2);
            pg.plot(&xs, &y1, 'A', false);

            // 二次谐波：青色，较细
            pg.slw(2);
            pg.sci(5);
            pg.plot(&xs, &y2, 'A', false);

            // 沿两列波同步运动的粒子
            let px = phase % TAU;
            pg.sci(4); // 品红：主波波峰处
            pg.pt(&[px], &[(px - phase).sin()], 2);
            pg.sci(3); // 红：谐波处
            pg.pt(&[px], &[0.55 * (2.0 * (px - phase)).sin()], 4);

            // 相位读数（右下角，纯 ASCII 避免字体转义问题）
            let deg = (phase / TAU * 360.0).round() as i32;
            pg.sci(7);
            pg.ptxt(4.4, -1.22, 0.0, 0.0, &format!("phase = {deg} deg"));
        })
        .expect("绘制帧失败");
    }

    println!(
        "已渲染 {frames} 帧 → {dir}/frame_*.png（用时 {:?}）",
        t0.elapsed()
    );
}
