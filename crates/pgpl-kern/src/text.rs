//! 文本排版辅助：把设备状态映射为 [`pgpl_core::text::TextStyle`]，
//! 并提供 `PGTXT`/`PGPTXT`/`PGQLAB` 需要的位置计算与包围盒查询。

use pgpl_core::geom::{Pt, Rect};
use pgpl_core::text::{self as core_text, Layout, TextStyle};

use crate::driver::{LineStyle, Prim};
use crate::state::State;

/// 由设备状态构造文本样式。
///
/// `height` 取大写字符高度（像素），与 PGPLOT 的 `CHAS = 8.4*GRCSCL` 一致；
/// `ratio` 使用 `PGCHR` 设定的宽高比。
pub fn style_of(st: &State) -> TextStyle {
    TextStyle {
        font: st.attrs.font,
        height: st.attrs.char_h,
        orient: 0.0,
        ratio: st.attrs.chratio,
        center: false,
    }
}

/// 布局一段文本（世界坐标无关，仅几何）。
pub fn layout(st: &State, text: &str) -> Layout {
    core_text::layout(text, &style_of(st))
}

/// 把字形路径平移到 DC 位置并转为像素图元。
///
/// `angle` 为度（逆时针），`just` 为沿文本方向的对齐量（0/0.5/1）。
pub fn place(st: &State, x_dc: f32, y_dc: f32, angle: f32, just: f32, text: &str) -> Vec<Prim> {
    let mut ts = style_of(st);
    ts.orient = angle;
    let l = core_text::layout(text, &ts);
    let rad = angle.to_radians();
    let off = l.advance.x * just;
    // 对齐位移沿文本方向
    let ux = rad.cos() * off;
    let uy = rad.sin() * off;
    glyphs(st, &l.path, x_dc - ux, y_dc - uy)
}

/// 以 (0,0) 为中心放置文本（对应 `PGTXT` 的 `FJUST=0.5` 情形）。
pub fn place_centered(st: &State, x_dc: f32, y_dc: f32, angle: f32, text: &str) -> Vec<Prim> {
    place(st, x_dc, y_dc, angle, 0.5, text)
}

/// 把 [`core_text::Layout`] 的字形路径转成描边图元。
pub fn glyphs(st: &State, path: &[Vec<Pt>], x_dc: f32, y_dc: f32) -> Vec<Prim> {
    let page_h = st.geom.page_h;
    let color = st.attrs.ci;
    // PGPLOT 的字形笔画使用当前线宽，但最小为 1 像素
    let width = st.attrs.lwidth.max(1.0);
    let mut out = Vec::with_capacity(path.len());
    for pl in path {
        if pl.len() < 2 {
            continue;
        }
        let pts: Vec<Pt> = pl
            .iter()
            .map(|p| {
                // 字形 y 向上、以基线左端为原点 → DC（y 向上）→ 像素（y 向下）
                Pt::new(p.x + x_dc, page_h - (p.y + y_dc))
            })
            .collect();
        out.push(Prim::Stroke {
            pts,
            width,
            style: LineStyle::Solid,
            color,
        });
    }
    out
}

/// 文本包围盒（DC 像素，y 向上），对应 `PGQTXT`。
///
/// `x`/`y` 为字符串左下角（已考虑 `just`）的 DC 坐标。
pub fn text_box(st: &State, text: &str, angle: f32, just: f32) -> Rect {
    let mut ts = style_of(st);
    ts.orient = angle;
    let l = core_text::layout(text, &ts);
    let rad = angle.to_radians();
    let off = l.advance.x * just;
    let (dx, dy) = (-rad.cos() * off, -rad.sin() * off);
    let b = l.bbox;
    Rect::new(b.x0 + dx, b.y0 + dy, b.x1 + dx, b.y1 + dy)
}

/// 字符串宽度（设备像素），对应 `GRLEN`。
pub fn string_width(st: &State, text: &str) -> f32 {
    core_text::string_width(text, &style_of(st))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Geom, Win};

    fn state() -> State {
        let mut g = Geom::new(640, 480, 80.0, 80.0);
        g.set_viewport(64.0, 64.0, 512.0, 352.0);
        let mut s = State::new(g);
        s.win = Win::default();
        s.recalc_scale();
        s.attrs.char_h = 16.8; // GRCSCL = 2
        s
    }

    #[test]
    fn style_tracks_state() {
        let s = state();
        let ts = style_of(&s);
        assert_eq!(ts.height, 16.8);
        assert_eq!(ts.font, 1);
        let w = string_width(&s, "AB");
        // PGPLOT: 每字符进给 = LX*CHAS/21，Hershey 单线体 LX≈21..25
        assert!(w > 20.0 && w < 45.0, "两字符宽度应接近 2*CHAS: {w}");
        assert!(w > 1.5 * ts.height, "宽度应大于字高: {w} vs {}", ts.height);
    }

    #[test]
    fn place_produces_strokes_below_baseline() {
        let s = state();
        // 像素 y 向下：基线在 DC y=100 → 像素 y = 480-100 = 380
        let prims = place(&s, 50.0, 100.0, 0.0, 0.0, "Hg");
        assert!(!prims.is_empty());
        let mut ymin = f32::MAX;
        let mut ymax = f32::MIN;
        for p in &prims {
            if let Prim::Stroke { pts, .. } = p {
                for q in pts {
                    ymin = ymin.min(q.y);
                    ymax = ymax.max(q.y);
                }
            }
        }
        // 大写在基线之上 → 像素 y 小于基线像素；降部 'g' 在之下
        assert!(ymin < 380.0, "大写应在基线上方, ymin={ymin}");
        assert!(ymax > 380.0, "'g' 降部应在基线下方, ymax={ymax}");
    }

    #[test]
    fn justification_shifts_left() {
        let s = state();
        let l = place(&s, 100.0, 100.0, 0.0, 0.0, "AB");
        let r = place(&s, 100.0, 100.0, 0.0, 1.0, "AB");
        let first = |v: &Vec<Prim>| {
            if let Prim::Stroke { pts, .. } = &v[0] {
                pts[0].x
            } else {
                unreachable!()
            }
        };
        assert!(first(&r) < first(&l), "just=1 应把文本左移");
    }

    #[test]
    fn text_box_matches_layout() {
        let s = state();
        let b = text_box(&s, "ABC", 0.0, 0.0);
        assert!(b.w() > 0.0 && b.h() > 0.0);
        assert!(b.x0 >= -0.001);
        let c = text_box(&s, "ABC", 0.0, 0.5);
        assert!(c.x0 < 0.0, "居中时左端应为负");
        assert!((c.w() - b.w()).abs() < 1e-3);
    }

    #[test]
    fn rotated_text_is_taller_than_wide() {
        let s = state();
        let h = text_box(&s, "AB", 90.0, 0.0);
        assert!(h.h() > h.w(), "90 度旋转后应高大于宽: {:?}", h);
    }
}
