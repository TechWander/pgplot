//! 直接用最底层 API 画一张图，用于验证光栅化/字体/图像/PNG 编码。
//!
//! 运行：`cargo run -p pgpl-core --example showcase -- /tmp/showcase.png`
//! 校验：`python3 tools/verify_png.py /tmp/showcase.png`

use pgpl_core::color::{ColorMap, Rgb};
use pgpl_core::frame::Frame;
use pgpl_core::geom::Pt;
use pgpl_core::image::Image;
use pgpl_core::markers::{self, MarkerStyle};
use pgpl_core::{png, raster, text};

/// 画布尺寸
const W: u32 = 480;
const H: u32 = 340;
/// 绘图边框内边距
const PAD: f32 = 16.0;

fn main() {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "/tmp/showcase.png".into());
    let mut fr = Frame::new(W, H);
    let mut map = ColorMap::standard(33);
    map.grey_ramp(16, 32);
    fr.clear(Rgb::new(0, 0, 0));

    // ---- 1) 边框 ------------------------------------------------------------
    let x0 = PAD;
    let y0 = PAD;
    let x1 = W as f32 - PAD;
    let y1 = H as f32 - PAD;
    raster::stroke(
        &mut fr,
        &[
            Pt::new(x0, y0),
            Pt::new(x1, y0),
            Pt::new(x1, y1),
            Pt::new(x0, y1),
            Pt::new(x0, y0),
        ],
        1.5,
        map.get(1),
        None,
    );

    // ---- 2) 上排 marker：0..=31 正符号 + 负多边形 --------------------------
    let ch = 12.0;
    for k in 0..34 {
        let sym = if k < 32 { k } else { -(k - 29) };
        let ms = MarkerStyle {
            symbol: sym,
            height: ch,
            ratio: 1.0,
            font: 1,
            orient: 0.0,
        };
        let p = Pt::new(28.0 + (k % 17) as f32 * 25.0, 34.0 + (k / 17) as f32 * 24.0);
        if let Some(g) = markers::build(&ms) {
            // marker 字形 y 向上 → 落到帧缓冲时翻转
            let flip = |q: &Pt| Pt::new(q.x + p.x, p.y - q.y);
            match g {
                markers::Geometry::Strokes(path) => {
                    let moved: Vec<Vec<Pt>> =
                        path.iter().map(|s| s.iter().map(flip).collect()).collect();
                    raster::stroke_path(&mut fr, &moved, 1.0, map.get(3), None);
                }
                markers::Geometry::Fill(poly) => {
                    let moved: Vec<Pt> = poly.iter().map(flip).collect();
                    raster::fill_polygon(&mut fr, &moved, map.get(3));
                }
            }
        }
    }

    // ---- 3) 填充多边形 + 圆盘（验证非零环绕与抗锯齿）----------------------
    raster::fill_polygon(
        &mut fr,
        &[
            Pt::new(50.0, 100.0),
            Pt::new(130.0, 118.0),
            Pt::new(105.0, 172.0),
            Pt::new(42.0, 152.0),
        ],
        map.get(2),
    );
    raster::fill_shapes(
        &mut fr,
        &[raster::disc(Pt::new(190.0, 138.0), 28.0, 48)],
        map.get(7),
    );
    // 带孔形状（外方 + 内方反向）：非零环绕应留下方框
    raster::fill_shapes(
        &mut fr,
        &[
            vec![
                Pt::new(240.0, 100.0),
                Pt::new(310.0, 100.0),
                Pt::new(310.0, 172.0),
                Pt::new(240.0, 172.0),
            ],
            vec![
                Pt::new(300.0, 110.0),
                Pt::new(250.0, 110.0),
                Pt::new(250.0, 162.0),
                Pt::new(300.0, 162.0),
            ],
        ],
        map.get(5),
    );

    // ---- 4) 正弦（实线）/ 余弦（虚线加粗），带刻度 -------------------------
    let cy = 218.0f32;
    let amp = 38.0f32;
    let mut sin_pts: Vec<Pt> = Vec::new();
    let mut cos_pts: Vec<Pt> = Vec::new();
    for i in 0..=240 {
        let t = i as f32 / 240.0;
        let x = x0 + t * (x1 - x0);
        sin_pts.push(Pt::new(
            x,
            cy - (t * std::f32::consts::PI * 4.0).sin() * amp,
        ));
        cos_pts.push(Pt::new(
            x,
            cy - (t * std::f32::consts::PI * 4.0).cos() * amp,
        ));
    }
    raster::stroke(&mut fr, &sin_pts, 1.0, map.get(3), None);
    let dash = raster::Dash::dashed(x1 - x0);
    raster::stroke(&mut fr, &cos_pts, 2.5, map.get(6), Some(&dash));
    // 刻度线
    let mut ticks: Vec<Pt> = Vec::new();
    for i in 0..=10 {
        let x = x0 + (x1 - x0) * i as f32 / 10.0;
        ticks.push(Pt::new(x, y1));
        ticks.push(Pt::new(x, y1 - 6.0));
    }
    raster::stroke_path(
        &mut fr,
        &ticks.chunks(2).map(|c| c.to_vec()).collect::<Vec<_>>(),
        1.0,
        map.get(1),
        None,
    );

    // ---- 5) 文本（转义：上下标、希腊字母、字形号、字体切换）---------------
    let st = text::TextStyle {
        font: 1,
        height: 13.0,
        orient: 0.0,
        ratio: 1.0,
        center: false,
    };
    for (i, s) in [
        "PGPLOT in Rust",
        "x\\u2 + y\\d2 = \\gs\\gw  a\\bb  c\\\\d",
        "\\(501)\\(502)\\(503)  \\frR\\fiI\\fsS\\fnN",
    ]
    .iter()
    .enumerate()
    {
        let l = text::layout(s, &st);
        let org = Pt::new(24.0, 272.0 + i as f32 * 20.0);
        // 字形 y 向上，帧缓冲 y 向下 → 平移时翻转 y
        let moved: Vec<Vec<Pt>> = l
            .path
            .iter()
            .map(|pl| {
                pl.iter()
                    .map(|p| Pt::new(p.x + org.x, org.y - p.y))
                    .collect()
            })
            .collect();
        raster::stroke_path(&mut fr, &moved, 1.2, map.get(1), None);
    }

    // ---- 6) 旋转文本（orient != 0 走完整 COS/SINA 变换）-------------------
    let rot = text::TextStyle { orient: 30.0, ..st };
    let l = text::layout("rotate 30", &rot);
    let org = Pt::new(340.0, 288.0);
    let moved: Vec<Vec<Pt>> = l
        .path
        .iter()
        .map(|pl| {
            pl.iter()
                .map(|p| Pt::new(p.x + org.x, org.y - p.y))
                .collect()
        })
        .collect();
    raster::stroke_path(&mut fr, &moved, 1.2, map.get(9), None);

    // ---- 7) 索引图像贴图（右上）：验证采样与调色板映射 --------------------
    let mut img = Image::new(32, 24);
    for y in 0..24 {
        for x in 0..32 {
            img.set(x, y, (x + y / 8).min(32) as u8);
        }
    }
    raster::draw_indexed(
        &mut fr,
        (x1 - 120.0, 68.0, x1 - 20.0, 140.0),
        &img,
        &map,
        false,
    );

    let bytes = png::encode_frame(&fr);
    std::fs::write(&out, &bytes).expect("写入失败");
    println!(
        "wrote {} ({} bytes), checksum={:016x}, inked={}",
        out,
        bytes.len(),
        fr.checksum(),
        fr.count_non_background(Rgb::new(0, 0, 0))
    );

    // 同时输出调色板版本，比较体积
    let pal_bytes = png::encode_frame_indexed(&fr, &map);
    let alt = out.replace(".png", "-indexed.png");
    std::fs::write(&alt, &pal_bytes).expect("写入失败");
    println!("wrote {} ({} bytes)", alt, pal_bytes.len());
}
