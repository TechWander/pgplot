//! 图形标记（graph marker）几何生成 —— 对齐 PGPLOT `src/grmker.f`。
//!
//! PGPLOT 的 marker 语义：
//!
//! * `0..=31` —— 专用标记符号（经 `GRSYMK` 映射到 Hershey 字形）
//! * `32..=127` —— 当前字体的对应 ASCII 字符
//! * `>127` —— 直接作为 Hershey 字形号
//! * `<0` —— 内接正多边形，边数 `clamp(|symbol|, 3, 31)`，网格半径 8，填充绘制
//!
//! 与文本的关键差别：marker 字形以 **(0,0) 为中心**，而文本以基线左端为
//! 原点，因此这里不做 `extents` 平移，只做等比缩放。输出与 [`crate::text`]
//! 同为矢量路径，矢量驱动（PostScript/SVG/远程）与位图驱动共用一套结果。

use crate::font::{self, CAP_HEIGHT_UNITS};
use crate::frame::Frame;
use crate::geom::{deg2rad, Path, Polyline, Pt};
use crate::raster;

/// 负 marker 的正多边形半径（Hershey 网格单位）。
pub const POLY_RADIUS: f32 = 8.0;
/// 硬件 marker 支持的最大符号号（超过则由内核自绘）。
pub const MAX_HW_SYMBOL: i32 = 31;

/// 一个 marker 的几何描述。
#[derive(Clone, Debug)]
pub enum Geometry {
    /// 正符号：按当前线型/线宽描边。
    Strokes(Path),
    /// 负符号：闭合多边形，按填充风格绘制。
    Fill(Polyline),
}

impl Geometry {
    /// 空几何（无任何可绘图元）。
    pub fn is_empty(&self) -> bool {
        match self {
            Geometry::Strokes(p) => p.iter().all(|s| s.len() < 2),
            Geometry::Fill(p) => p.len() < 3,
        }
    }

    /// 平移到指定中心。
    pub fn shifted(&self, c: Pt) -> Geometry {
        match self {
            Geometry::Strokes(p) => Geometry::Strokes(
                p.iter()
                    .map(|s| s.iter().map(|q| Pt::new(q.x + c.x, q.y + c.y)).collect())
                    .collect(),
            ),
            Geometry::Fill(poly) => {
                Geometry::Fill(poly.iter().map(|q| Pt::new(q.x + c.x, q.y + c.y)).collect())
            }
        }
    }

    /// 包围盒半径（用于裁剪粗判）。
    pub fn radius(&self) -> f32 {
        let mut r = 0.0f32;
        match self {
            Geometry::Strokes(p) => {
                for s in p {
                    for q in s {
                        r = r.max(q.x.abs()).max(q.y.abs());
                    }
                }
            }
            Geometry::Fill(poly) => {
                for q in poly {
                    r = r.max(q.x.abs()).max(q.y.abs());
                }
            }
        }
        r
    }
}

/// 标记绘制参数（各量均以输出坐标单位表示）。
#[derive(Copy, Clone, Debug)]
pub struct MarkerStyle {
    /// PGPLOT 符号号（可为负）
    pub symbol: i32,
    /// 字符大写高度，与 [`crate::text::TextStyle::height`] 同一约定，
    /// 从而保证 marker 与文字的相对大小和 PGPLOT 一致
    pub height: f32,
    /// x/y 像素比（PGPLOT 的 RATIO），各向同性时为 1.0
    pub ratio: f32,
    /// 字体 1..4（仅 ASCII/标记映射时使用）
    pub font: u8,
    /// 逆时针旋转角（度），PGPLOT 的 GRMKER 固定为 0
    pub orient: f32,
}

impl MarkerStyle {
    pub fn new(symbol: i32, height: f32) -> MarkerStyle {
        MarkerStyle {
            symbol,
            height,
            ratio: 1.0,
            font: 1,
            orient: 0.0,
        }
    }
}

/// 生成以原点为中心的 marker 几何；字形缺失时返回 `None`。
pub fn build(st: &MarkerStyle) -> Option<Geometry> {
    let unit = st.height / CAP_HEIGHT_UNITS;
    if st.symbol < 0 {
        // 负符号：内接正多边形（半径 8 网格单位）
        let nv = st.symbol.abs().clamp(3, 31);
        let angle = deg2rad(st.orient);
        let poly: Polyline = (0..nv)
            .map(|i| {
                // PGPLOT: THETA = pi*(2*(i-1)/nv + 0.5) - ANGLE
                let theta = std::f32::consts::PI * (2.0 * i as f32 / nv as f32 + 0.5) - angle;
                Pt::new(
                    theta.cos() * POLY_RADIUS * unit * st.ratio,
                    theta.sin() * POLY_RADIUS * unit,
                )
            })
            .collect();
        return Some(Geometry::Fill(poly));
    }
    let sym = if st.symbol > 127 {
        st.symbol as u16
    } else {
        font::symbol_for(st.symbol as u32, st.font)
    };
    let g = font::glyph(sym)?;
    let ang = deg2rad(st.orient);
    let (cosa, sina) = (ang.cos() * unit, ang.sin() * unit);
    let mut path: Path = Vec::new();
    for s in g.strokes() {
        let mut line: Polyline = Vec::with_capacity(s.len());
        for (gx, gy) in s.iter() {
            let (gx, gy) = (gx as f32, gy as f32);
            // PGPLOT: XCUR = XORG + (COSA*LX - SINA*LY)*RATIO
            //         YCUR = YORG + (SINA*LX + COSA*LY)
            line.push(Pt::new(
                (cosa * gx - sina * gy) * st.ratio,
                sina * gx + cosa * gy,
            ));
        }
        if line.len() >= 2 {
            path.push(line);
        } else if line.len() == 1 {
            // 单点字形（marker 0 之类）：退化为短线，保证可见
            let p = line[0];
            path.push(vec![p, Pt::new(p.x + 0.01, p.y)]);
        }
    }
    if path.is_empty() {
        return None;
    }
    Some(Geometry::Strokes(path))
}

/// 在位图上绘制一组 marker。
///
/// * `pts` —— 中心位置（像素坐标）
/// * `width` —— 描边线宽（像素）
/// * `fill` —— 负符号是否按填充绘制（false 时只描边轮廓）
pub fn draw_points(
    fr: &mut Frame,
    pts: &[Pt],
    st: &MarkerStyle,
    width: f32,
    color: crate::color::Rgb,
    fill: bool,
) {
    let g = match build(st) {
        Some(g) => g,
        None => return,
    };
    for p in pts {
        let s = g.shifted(*p);
        match s {
            Geometry::Strokes(path) => raster::stroke_path(fr, &path, width, color, None),
            Geometry::Fill(poly) => {
                if fill {
                    raster::fill_polygon(fr, &poly, color);
                } else {
                    raster::stroke(fr, &poly, width, color, None);
                }
            }
        }
    }
}

/// 把 PGPLOT 符号号转换为「驱动硬件 marker」请求时的缩放因子。
///
/// PGPLOT 通过 ESCAPE(28) 传 `RBUF(4) = GRCFAC/2.5`，等价于此处的
/// `height / CAP_HEIGHT_UNITS`（即 1 个网格单位对应的输出长度）。
pub fn grid_unit(height: f32) -> f32 {
    height / CAP_HEIGHT_UNITS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgb;

    #[test]
    fn positive_symbol_is_stroked_and_centered() {
        // marker 4（圆）：字形以原点为中心，包围盒应对称
        let st = MarkerStyle::new(4, 21.0);
        let g = build(&st).expect("marker 4 应有字形");
        match &g {
            Geometry::Strokes(p) => assert!(p.iter().any(|s| s.len() >= 3)),
            Geometry::Fill(_) => panic!("正符号不应产生填充多边形"),
        }
        assert!(g.radius() > 3.0 && g.radius() < 20.0, "半径 {}", g.radius());
    }

    #[test]
    fn negative_symbol_is_regular_polygon() {
        let st = MarkerStyle::new(-6, 21.0);
        let g = build(&st).expect("负符号应有多边形");
        let poly = match &g {
            Geometry::Fill(p) => p.clone(),
            Geometry::Strokes(_) => panic!("负符号应产生填充多边形"),
        };
        assert_eq!(poly.len(), 6);
        // 半径 = 8 网格单位 * (21/21) = 8
        for p in &poly {
            let r = (p.x * p.x + p.y * p.y).sqrt();
            assert!((r - 8.0).abs() < 1e-3, "顶点半径 {}", r);
        }
    }

    #[test]
    fn negative_symbol_clamps_vertex_count() {
        assert_eq!(
            match build(&MarkerStyle::new(-1, 21.0)).unwrap() {
                Geometry::Fill(p) => p.len(),
                _ => 0,
            },
            3
        );
        assert_eq!(
            match build(&MarkerStyle::new(-99, 21.0)).unwrap() {
                Geometry::Fill(p) => p.len(),
                _ => 0,
            },
            31
        );
    }

    #[test]
    fn ascii_symbol_uses_current_font() {
        // marker 65 == 'A'：字体 1（simple）与字体 2（roman）笔画数不同
        let g1 = build(&MarkerStyle {
            symbol: 65,
            font: 1,
            ..style_base()
        })
        .expect("'A' 字体 1");
        let g2 = build(&MarkerStyle {
            symbol: 65,
            font: 2,
            ..style_base()
        })
        .expect("'A' 字体 2");
        let n = |g: &Geometry| match g {
            Geometry::Strokes(p) => p.len(),
            Geometry::Fill(_) => 0,
        };
        assert!(n(&g1) >= 2, "simple A 笔画数 {}", n(&g1));
        assert!(n(&g2) >= 3, "roman A 笔画数 {}", n(&g2));
    }

    fn style_base() -> MarkerStyle {
        MarkerStyle {
            symbol: 65,
            height: 21.0,
            ratio: 1.0,
            font: 1,
            orient: 0.0,
        }
    }

    #[test]
    fn direct_hershey_number() {
        // >127 直接当作 Hershey 字形号
        let g = build(&MarkerStyle::new(841, 21.0)).expect("841 应存在");
        match g {
            Geometry::Strokes(p) => assert_eq!(p.len(), 1),
            _ => panic!("841 是描边字形"),
        }
    }

    #[test]
    fn draws_into_frame() {
        let mut fr = Frame::new(40, 40);
        fr.clear(Rgb::new(0, 0, 0));
        let st = MarkerStyle::new(2, 14.0); // 'x' 形标记
        let pts = [Pt::new(20.0, 20.0)];
        draw_points(&mut fr, &pts, &st, 1.0, Rgb::new(255, 255, 255), true);
        assert!(fr.count_non_background(Rgb::new(0, 0, 0)) > 10);
    }

    #[test]
    fn ratio_stretches_x() {
        let st = MarkerStyle::new(-4, 21.0);
        let a = build(&st).unwrap().radius();
        let b = build(&MarkerStyle { ratio: 2.0, ..st }).unwrap().radius();
        assert!((b - 2.0 * a).abs() < 1e-3, "{} vs {}", a, b);
    }
}
