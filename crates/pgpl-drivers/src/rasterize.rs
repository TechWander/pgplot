//! 图元 → 像素渲染：光栅后端 ( PNG/PPM/窗口 ) 的共享实现。
//!
//! [`pgpl_kern::driver::Prim`] 的四类图元在这里统一落到
//! [`pgpl_core::frame::Frame`]：
//!
//! - [`Prim::Stroke`] → `raster::stroke`（线宽/线型直通）；
//! - [`Prim::Fill`] → 非零环绕填充 + 可选阴影线 + 可选边界；
//! - [`Prim::Image`] → 索引图贴图（图元自带色表）；
//! - [`Prim::Clip`] → 帧缓冲裁剪盒。
//!
//! 阴影线 ([`hatch_lines`]) 同时被矢量后端 ( PS/SVG ) 复用：把带
//! `Hatch` 样式的填充展开成一组线段，再按普通描边输出，两个后端
//! 因此得到一致的视觉结果。

use pgpl_core::frame::Frame;
use pgpl_core::geom::Pt;
use pgpl_core::raster;
use pgpl_kern::driver::{LineStyle, Prim, RenderCtx};
/// 把一批图元渲染进帧缓冲。
pub fn render(fr: &mut Frame, prims: &[Prim], ctx: &RenderCtx<'_>) {
    for p in prims {
        render_one(fr, p, ctx);
    }
}

fn render_one(fr: &mut Frame, p: &Prim, ctx: &RenderCtx<'_>) {
    match p {
        Prim::Stroke {
            pts,
            width,
            style,
            color,
        } => {
            let rgb = ctx.colors.get(*color as i32);
            let dash = style.dash(*width);
            raster::stroke(fr, pts, *width, rgb, dash.as_ref());
        }
        Prim::Fill {
            rings,
            color,
            style,
            width,
            hatch,
        } => {
            let rgb = ctx.colors.get(*color as i32);
            if style.filled() {
                raster::fill_shapes(fr, rings, rgb);
            }
            if style.hatched() {
                for seg in hatch_lines(rings, hatch.0, hatch.1, hatch.2) {
                    raster::stroke(fr, &seg, *width, rgb, None);
                }
            }
            if style.stroked() {
                for ring in rings {
                    raster::stroke(fr, ring, *width, rgb, None);
                }
            }
        }
        Prim::Image {
            dst,
            img,
            cmap,
            smooth,
        } => {
            let r = dst.normalized();
            raster::draw_indexed(fr, (r.x0, r.y0, r.x1, r.y1), img, cmap, *smooth);
        }
        Prim::Clip { rect } => {
            fr.set_clip(rect.map(|(x0, y0, x1, y1)| (x0 as i32, y0 as i32, x1 as i32, y1 as i32)));
        }
    }
}

/// 与阴影线方向平行的扫描线集合（两端点在世界/像素坐标）。
///
/// 算法：把环集投影到 `(u, v)` 平面（`u` 沿阴影方向、`v` 沿法向），
/// 对每条 `v = k*sep + phase` 的扫描线求与各边的交点 `u`，排序后按
/// 非零环绕的偶奇配对生成线段。多环时孔洞自然产生偶数段。
pub fn hatch_lines(rings: &[Vec<Pt>], angle_deg: f32, sep: f32, phase: f32) -> Vec<Vec<Pt>> {
    if rings.is_empty() || sep <= 0.0 {
        return Vec::new();
    }
    let th = angle_deg.to_radians();
    let (du, dv) = (th.cos(), th.sin());
    // 环的全部顶点在法向上的投影范围
    let mut vmin = f32::MAX;
    let mut vmax = f32::MIN;
    for ring in rings {
        for p in ring {
            let v = p.x * -dv + p.y * du;
            vmin = vmin.min(v);
            vmax = vmax.max(v);
        }
    }
    // 首条扫描线位置：把范围下界推到相位网格上（相位为绝对像素平移）
    let first = ((vmin - phase) / sep).ceil() * sep + phase;
    let mut segs = Vec::new();
    let mut k = 0usize;
    loop {
        let vk = first + k as f32 * sep;
        if vk > vmax {
            break;
        }
        k += 1;
        // 收集扫描线与所有边的交点（u 值）
        let mut xs: Vec<f32> = Vec::new();
        for ring in rings {
            let n = ring.len();
            if n < 3 {
                continue;
            }
            for i in 0..n {
                let a = &ring[i];
                let b = &ring[(i + 1) % n];
                let (va, vb) = (a.x * -dv + a.y * du, b.x * -dv + b.y * du);
                if (va - vk) * (vb - vk) < 0.0 {
                    let t = (vk - va) / (vb - va);
                    xs.push(a.x * du + a.y * dv + t * ((b.x - a.x) * du + (b.y - a.y) * dv));
                }
            }
        }
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        // 偶奇配对（非零环绕下的可见段）
        for c in xs.chunks_exact(2) {
            let (u0, u1) = (c[0], c[1]);
            segs.push(vec![
                Pt::new(u0 * du + vk * -dv, u0 * dv + vk * du),
                Pt::new(u1 * du + vk * -dv, u1 * dv + vk * du),
            ]);
        }
    }
    segs
}

/// 矢量后端用的图元展开：把 `Hatch`/`HatchBorder` 填充拆成
/// （可选的）实心填充 + 阴影线描边 + （可选的）边界描边，
/// 使 PS/SVG 只需处理 `Solid` 填充与普通描边。
pub fn expand_for_vector(prims: &[Prim]) -> Vec<Prim> {
    let mut out = Vec::new();
    for p in prims {
        match p {
            Prim::Fill {
                rings,
                color,
                style,
                width,
                hatch,
            } => {
                if style.filled() {
                    out.push(Prim::Fill {
                        rings: rings.clone(),
                        color: *color,
                        style: pgpl_kern::driver::FillStyle::Solid,
                        width: *width,
                        hatch: (0.0, 0.0, 0.0),
                    });
                }
                if style.hatched() {
                    for seg in hatch_lines(rings, hatch.0, hatch.1, hatch.2) {
                        out.push(Prim::Stroke {
                            pts: seg,
                            width: *width,
                            style: LineStyle::Solid,
                            color: *color,
                        });
                    }
                }
                if style.stroked() {
                    for ring in rings {
                        out.push(Prim::Stroke {
                            pts: ring.clone(),
                            width: *width,
                            style: LineStyle::Solid,
                            color: *color,
                        });
                    }
                }
            }
            other => out.push(other.clone()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pgpl_core::color::{ColorMap, Rgb};
    use pgpl_core::geom::Rect;
    use pgpl_core::image::Image;
    use std::sync::Arc;

    fn ctx() -> RenderCtx<'static> {
        // RenderCtx 借用色表，测试里用 leaked 让生命周期满足
        let cmap: &'static ColorMap = Box::leak(Box::new(ColorMap::standard(16)));
        RenderCtx {
            colors: cmap,
            bg: Rgb::new(0, 0, 0),
            page_h: 100.0,
        }
    }

    #[test]
    fn stroke_lands_pixels() {
        let c = ctx();
        let mut fr = Frame::new(100, 100);
        render(
            &mut fr,
            &[Prim::Stroke {
                pts: vec![Pt::new(10.0, 10.0), Pt::new(90.0, 90.0)],
                width: 1.0,
                style: LineStyle::Solid,
                color: 1,
            }],
            &c,
        );
        assert!(
            fr.count_non_background(Rgb::new(0, 0, 0)) > 0,
            "白线应改变像素"
        );
    }

    #[test]
    fn fill_and_clip_work() {
        let c = ctx();
        let mut fr = Frame::new(100, 100);
        let ring = vec![
            Pt::new(20.0, 20.0),
            Pt::new(80.0, 20.0),
            Pt::new(80.0, 80.0),
            Pt::new(20.0, 80.0),
        ];
        render(
            &mut fr,
            &[
                Prim::Clip {
                    rect: Some((0.0, 0.0, 50.0, 100.0)),
                },
                Prim::Fill {
                    rings: vec![ring],
                    color: 2,
                    style: pgpl_kern::driver::FillStyle::Solid,
                    width: 1.0,
                    hatch: (0.0, 0.0, 0.0),
                },
            ],
            &c,
        );
        // 左半应着色、右半（裁剪外）应保持背景
        assert!(fr.count_non_background(Rgb::new(0, 0, 0)) > 0);
        assert_eq!(fr.get(90, 50), Rgb::new(0, 0, 0), "裁剪盒外不落地");
        render(&mut fr, &[Prim::Clip { rect: None }], &c);
    }

    #[test]
    fn hatch_lines_are_parallel_and_spaced() {
        // 顶点刻意偏离网格，避免扫描线恰好穿过顶点时交点数为零
        let ring = vec![
            Pt::new(5.0, 3.0),
            Pt::new(95.0, 3.0),
            Pt::new(95.0, 97.0),
            Pt::new(5.0, 97.0),
        ];
        let segs = hatch_lines(&[ring], 45.0, 10.0, 0.0);
        assert!(!segs.is_empty(), "应有阴影线");
        // 45° 的线段两端满足 x-y 为常数（与方向 (1,1) 平行）
        for s in &segs {
            let d = (s[0].y - s[0].x) - (s[1].y - s[1].x);
            assert!(d.abs() < 1.0, "线段应平行于 45° 方向");
        }
        // 间距：相邻线段在法向上的投影差 ≈ 10
        let mut offs: Vec<f32> = segs
            .iter()
            .map(|s| s[0].x * -45f32.to_radians().sin() + s[0].y * 45f32.to_radians().cos())
            .collect();
        offs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for w in offs.windows(2) {
            assert!(
                (w[1] - w[0] - 10.0).abs() < 0.5,
                "间距应为 10: {}",
                w[1] - w[0]
            );
        }
    }

    #[test]
    fn image_and_hatch_render() {
        let c = ctx();
        let mut fr = Frame::new(120, 120);
        let img = Image::from_data(3, 3, vec![1, 2, 3, 2, 3, 4, 3, 4, 5]).unwrap();
        render(
            &mut fr,
            &[
                Prim::Image {
                    dst: Rect::new(0.0, 0.0, 60.0, 60.0),
                    img: Arc::new(img),
                    cmap: Arc::new(ColorMap::standard(16)),
                    smooth: false,
                },
                Prim::Fill {
                    rings: vec![vec![
                        Pt::new(70.0, 10.0),
                        Pt::new(110.0, 10.0),
                        Pt::new(110.0, 50.0),
                        Pt::new(70.0, 50.0),
                    ]],
                    color: 3,
                    style: pgpl_kern::driver::FillStyle::Hatch,
                    width: 1.0,
                    hatch: (45.0, 4.0, 0.0),
                },
            ],
            &c,
        );
        assert!(
            fr.count_non_background(Rgb::new(0, 0, 0)) > 10,
            "图像与阴影线都应落地"
        );
    }

    #[test]
    fn expand_converts_hatch_to_strokes() {
        let p = Prim::Fill {
            rings: vec![vec![
                Pt::new(0.0, 0.0),
                Pt::new(10.0, 0.0),
                Pt::new(10.0, 10.0),
            ]],
            color: 1,
            style: pgpl_kern::driver::FillStyle::HatchBorder,
            width: 1.0,
            hatch: (90.0, 3.0, 0.0),
        };
        let v = expand_for_vector(std::slice::from_ref(&p));
        let strokes = v
            .iter()
            .filter(|p| matches!(p, Prim::Stroke { .. }))
            .count();
        let fills = v.iter().filter(|p| matches!(p, Prim::Fill { .. })).count();
        assert!(strokes > 0, "阴影线 + 边界应成为描边");
        // Hatch 样式不含实心内部，故无 Fill 保留
        assert_eq!(fills, 0, "Hatch 样式无实心填充");
    }

    #[test]
    fn expand_keeps_solid_fill() {
        let solid = Prim::Fill {
            rings: vec![vec![
                Pt::new(0.0, 0.0),
                Pt::new(10.0, 0.0),
                Pt::new(10.0, 10.0),
            ]],
            color: 1,
            style: pgpl_kern::driver::FillStyle::Solid,
            width: 1.0,
            hatch: (0.0, 0.0, 0.0),
        };
        let v = expand_for_vector(&[solid]);
        assert_eq!(
            v.iter().filter(|p| matches!(p, Prim::Fill { .. })).count(),
            1,
            "Solid 填充原样保留"
        );
    }

    /// 占位驱动，保证 Dash 路径在 style.dash(width) 分支有覆盖。
    #[test]
    fn dash_stroke_renders() {
        let c = ctx();
        let mut fr = Frame::new(64, 64);
        let pat = [4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0, 4.0];
        render(
            &mut fr,
            &[Prim::Stroke {
                pts: vec![Pt::new(4.0, 32.0), Pt::new(60.0, 32.0)],
                width: 1.0,
                style: LineStyle::Dash { code: 2, pat },
                color: 1,
            }],
            &c,
        );
        assert!(fr.count_non_background(Rgb::new(0, 0, 0)) > 0);
    }
}
