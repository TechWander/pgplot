//! 文本布局：把 PGPLOT 风格的转义字符串渲染为折线路径。
//!
//! 语义严格对齐 PGPLOT 5.2 内核：
//! * 转义解析 —— `src/grsyds.f`
//! * 逐字符绘制与步进 —— `src/grtext.f`
//! * 字符串测宽 —— `src/grlen.f`
//!
//! 输出是「路径」而不是位图，因此矢量驱动（PostScript/SVG/远程）与
//! 位图驱动可以共用同一套字形，画面与原版一致。

use crate::font::{
    self, CAP_HEIGHT_UNITS, SYM_ANGSTROM, SYM_CDOT, SYM_CDOT_SIMPLE, SYM_TIMES, SYM_TIMES_SIMPLE,
};
use crate::geom::{deg2rad, Path, Pt, Rect};

/// 控制符号（非字形），与 PGPLOT 内部约定一致。
pub const CTRL_UP: i32 = -1;
pub const CTRL_DOWN: i32 = -2;
pub const CTRL_BACK: i32 = -3;

/// 上下标逐级缩放系数（PGPLOT `GRTEXT` 使用 0.75）。
const SCRIPT_FACTOR: f32 = 0.75;
/// 上下标基线偏移（网格单位）。
const SCRIPT_BASE: f32 = 16.0;

/// 把字符串解码为符号号序列。
///
/// 返回值中 ≥0 的是 Hershey 字形号，<0 的是 [`CTRL_UP`]/[`CTRL_DOWN`]/
/// [`CTRL_BACK`] 控制码。PGPLOT 限制单串长度 ≤256 字符，此处同样截断
/// 以保证与原版测宽/排版一致。
pub fn decode(text: &str, font: u8) -> Vec<i32> {
    let mut out = Vec::new();
    decode_into(text, font, &mut out);
    out
}

/// [`decode`] 的复用缓冲版本（热路径避免重复分配）。
pub fn decode_into(text: &str, font: u8, out: &mut Vec<i32>) {
    out.clear();
    let bytes = latin1_bytes(text);
    let n = bytes.len().min(256);
    let mut ifont = font.clamp(1, 4);
    let mut j = 0usize;
    while j < n {
        let ch = bytes[j];
        if ch == b'\\' && j + 1 < n {
            let nx = bytes[j + 1];
            match nx {
                b'\\' => {
                    // GRSYDS：`\\` 落到普通字符分支，输出反斜杠字形
                    let sym = font::symbol_for(ch as u32, ifont);
                    out.push(sym as i32);
                    j += 2;
                    continue;
                }
                b'u' | b'U' => {
                    out.push(CTRL_UP);
                    j += 2;
                    continue;
                }
                b'd' | b'D' => {
                    out.push(CTRL_DOWN);
                    j += 2;
                    continue;
                }
                b'b' | b'B' => {
                    out.push(CTRL_BACK);
                    j += 2;
                    continue;
                }
                b'A' => {
                    out.push(SYM_ANGSTROM as i32);
                    j += 2;
                    continue;
                }
                b'x' => {
                    let s = if ifont == 1 {
                        SYM_TIMES_SIMPLE
                    } else {
                        SYM_TIMES
                    };
                    out.push(s as i32);
                    j += 2;
                    continue;
                }
                b'.' => {
                    let s = if ifont == 1 {
                        SYM_CDOT_SIMPLE
                    } else {
                        SYM_CDOT
                    };
                    out.push(s as i32);
                    j += 2;
                    continue;
                }
                b'(' => {
                    // \(nnn) 直接指定字形号，位数不限
                    let mut k = j + 2;
                    let mut val: i32 = 0;
                    while k < n && bytes[k].is_ascii_digit() {
                        val = val * 10 + (bytes[k] - b'0') as i32;
                        k += 1;
                    }
                    out.push(val);
                    // GRSYDS：有 ')' 则跳过它，否则退回重处理该字符
                    j = if k < n && bytes[k] == b')' { k + 1 } else { k };
                    continue;
                }
                b'm' | b'M' => {
                    // \mN / \mNN —— 图形标记（最多两位数字）
                    let mut k = j + 2;
                    let mut mark = 0i32;
                    let mut nd = 0;
                    while k < n && nd < 2 && bytes[k].is_ascii_digit() {
                        mark = mark * 10 + (bytes[k] - b'0') as i32;
                        k += 1;
                        nd += 1;
                    }
                    let sym = font::symbol_for(mark as u32, ifont);
                    out.push(sym as i32);
                    j = k;
                    continue;
                }
                b'f' | b'F' if j + 2 < n => {
                    // \fn \fr \fi \fs —— 切换字体（占 3 字符）
                    ifont = match bytes[j + 2] {
                        b'n' | b'N' => 1,
                        b'r' | b'R' => 2,
                        b'i' | b'I' => 3,
                        b's' | b'S' => 4,
                        _ => 1,
                    };
                    j += 3;
                    continue;
                }
                b'g' | b'G' if j + 2 < n => {
                    // \gX —— 希腊字母；不在表内时 GRSYDS 取 code 255
                    let c = bytes[j + 2] as char;
                    let code = font::greek_code(c).unwrap_or(255);
                    let sym = font::symbol_for(code, ifont);
                    out.push(sym as i32);
                    j += 3;
                    continue;
                }
                _ => {}
            }
        }
        // 普通字符。GRSYDS 把码 >303 的字符当空格；[`latin1_bytes`] 已保证
        // 输出 ≤255，而 Latin-1 高区（128..255）在 PGPLOT 中确有字形。
        let sym = font::symbol_for(ch as u32, ifont);
        out.push(sym as i32);
        j += 1;
    }
}

/// 把文本转成「PGPLOT 字符码」序列：ASCII/Latin-1 原样，
/// 常用 Unicode 符号做近似映射，其余替换为空格。
fn latin1_bytes(text: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let c = ch as u32;
        if c < 256 {
            v.push(c as u8);
        } else {
            // 常见排版符号 → Latin-1 等价物
            let rep = match ch {
                '–' | '—' => b'-',
                '‘' | '’' => b'\'',
                '“' | '”' => b'"',
                'α' => 0xE0, // 走 Latin-1 高位区（PGPLOT 亦如此近似）
                '×' => b'x',
                '·' => b'.',
                '°' => 0xB0,
                '±' => 0xB1,
                'µ' => 0xB5,
                _ => b' ',
            };
            v.push(rep);
        }
    }
    v
}

/// 一次文本布局的结果。
#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// 字形笔画集合（输出坐标单位）
    pub path: Path,
    /// 相对原点的包围盒（x0<=x1, y0<=y1）
    pub bbox: Rect,
    /// 末笔相对起点的位移
    pub advance: Pt,
}

/// 文本布局参数。
#[derive(Copy, Clone, Debug)]
pub struct TextStyle {
    /// 字体 1..4
    pub font: u8,
    /// 字符高度（大写高度，以输出坐标单位计）
    pub height: f32,
    /// 逆时针旋转角（度）
    pub orient: f32,
    /// x/y 像素比（各向同性时为 1.0），对应 PGPLOT 的 RATIO
    pub ratio: f32,
    /// 以首字符中心（true）还是左下角（false）定位
    pub center: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle {
            font: 1,
            height: 1.0,
            orient: 0.0,
            ratio: 1.0,
            center: false,
        }
    }
}

/// 布局一段文本，生成相对原点 (0,0) 的路径。
///
/// 调用方负责平移/旋转到最终位置（PGPLOT 内核也是在 DC 空间里
/// 直接累加 XORG/YORG）。
pub fn layout(text: &str, st: &TextStyle) -> Layout {
    let syms = decode(text, st.font);
    layout_symbols(&syms, st)
}

/// [`layout`] 的符号序列版本。
pub fn layout_symbols(syms: &[i32], st: &TextStyle) -> Layout {
    let unit = st.height / CAP_HEIGHT_UNITS;
    let ang = deg2rad(st.orient);
    let (cosa, sina) = (ang.cos() * unit, ang.sin() * unit);
    let ratio = st.ratio;

    let mut path: Path = Vec::new();
    let mut xorg = 0.0f32;
    let mut yorg = 0.0f32;
    let mut fntbas = 0.0f32;
    let mut fntfac = 1.0f32;
    let mut lvl = 0i32;
    // GRTEXT 的 DX/DY 保存「上一个字符」的位移，\b 回退时按当前缩放扣掉它
    let mut dx = 0.0f32;
    let mut dy = 0.0f32;

    for &sym in syms {
        if sym < 0 {
            match sym {
                CTRL_UP => {
                    lvl += 1;
                    fntbas += SCRIPT_BASE * fntfac;
                    fntfac = SCRIPT_FACTOR.powi(lvl.abs());
                }
                CTRL_DOWN => {
                    lvl -= 1;
                    fntfac = SCRIPT_FACTOR.powi(lvl.abs());
                    fntbas -= SCRIPT_BASE * fntfac;
                }
                CTRL_BACK => {
                    xorg -= dx * fntfac;
                    yorg -= dy * fntfac;
                }
                _ => {}
            }
            continue;
        }
        let g = match font::glyph(sym as u16) {
            Some(g) => g,
            None => continue,
        };
        let lx = (g.extents[4] - g.extents[3]) as f32;
        dx = cosa * lx * ratio;
        dy = sina * lx;
        let mut cur: Vec<Pt> = Vec::new();
        let mut pen_up = true;
        // GRTEXT 用 LXLAST/LYLAST 丢弃与上一点重合的坐标，避免零长度笔画
        let mut last_grid = (font::PEN_UP, font::PEN_END);
        for i in 0..g.len() {
            let gx = g.x(i);
            let gy = g.y(i);
            if gy == font::PEN_END {
                break;
            }
            if gx == font::PEN_UP {
                if cur.len() >= 2 {
                    path.push(std::mem::take(&mut cur));
                }
                cur.clear();
                pen_up = true;
                continue;
            }
            if (gx, gy) == last_grid {
                continue;
            }
            last_grid = (gx, gy);
            let rlx = (gx as f32 - g.extents[3] as f32) * fntfac;
            let rly = (gy as f32 - g.extents[1] as f32) * fntfac + fntbas;
            let p = Pt::new(
                xorg + (cosa * rlx - sina * rly) * ratio,
                yorg + (sina * rlx + cosa * rly),
            );
            if pen_up {
                cur.clear();
                pen_up = false;
            }
            cur.push(p);
        }
        if cur.len() >= 2 {
            path.push(cur);
        }
        xorg += dx * fntfac;
        yorg += dy * fntfac;
    }

    let mut bbox = path_bbox(&path);
    if st.center && !syms.is_empty() {
        // PGPLOT 的 CENTER 语义：整串中心置于原点
        let cx = (bbox.x0 + bbox.x1) * 0.5;
        let cy = (bbox.y0 + bbox.y1) * 0.5;
        for pl in path.iter_mut() {
            for p in pl.iter_mut() {
                p.x -= cx;
                p.y -= cy;
            }
        }
        bbox = Rect::new(bbox.x0 - cx, bbox.y0 - cy, bbox.x1 - cx, bbox.y1 - cy);
    }
    Layout {
        path,
        bbox,
        advance: Pt::new(xorg, yorg),
    }
}

/// 路径的轴对齐包围盒；空路径返回退化矩形。
pub fn path_bbox(path: &Path) -> Rect {
    let (mut x0, mut y0) = (f32::MAX, f32::MAX);
    let (mut x1, mut y1) = (f32::MIN, f32::MIN);
    for pl in path {
        for p in pl {
            if p.x < x0 {
                x0 = p.x;
            }
            if p.x > x1 {
                x1 = p.x;
            }
            if p.y < y0 {
                y0 = p.y;
            }
            if p.y > y1 {
                y1 = p.y;
            }
        }
    }
    if x0 > x1 || y0 > y1 {
        Rect::new(0.0, 0.0, 0.0, 0.0)
    } else {
        Rect::new(x0, y0, x1, y1)
    }
}

/// 字符串在水平方向的推进量（对应 PGPLOT `GRLEN`）。
pub fn string_width(text: &str, st: &TextStyle) -> f32 {
    let mut syms = Vec::new();
    decode_into(text, st.font, &mut syms);
    let unit = st.height / CAP_HEIGHT_UNITS;
    let ang = deg2rad(st.orient);
    let cosa = ang.cos() * unit;
    let mut d = 0.0f32;
    let mut fntfac = 1.0f32;
    let mut lvl = 0i32;
    let mut last = 0.0f32;
    for &sym in &syms {
        if sym < 0 {
            match sym {
                CTRL_UP => {
                    lvl += 1;
                    fntfac = SCRIPT_FACTOR.powi(lvl.abs());
                }
                CTRL_DOWN => {
                    lvl -= 1;
                    fntfac = SCRIPT_FACTOR.powi(lvl.abs());
                }
                CTRL_BACK => d -= last * fntfac,
                _ => {}
            }
            continue;
        }
        if let Some(g) = font::glyph(sym as u16) {
            last = cosa * (g.extents[4] - g.extents[3]) as f32 * st.ratio;
            d += last * fntfac;
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_ascii() {
        let s = decode("AB", 1);
        assert_eq!(s, vec![501, 502]);
    }

    #[test]
    fn escapes() {
        let s = decode("a\\ub", 1);
        assert_eq!(
            s,
            vec![
                font::symbol_for(97, 1) as i32,
                CTRL_UP,
                font::symbol_for(98, 1) as i32
            ]
        );
        let s = decode("\\d", 1);
        assert_eq!(s, vec![CTRL_DOWN]);
        let s = decode("\\A", 1);
        assert_eq!(s, vec![SYM_ANGSTROM as i32]);
        // \\ 表示反斜杠本身
        let s = decode("\\\\", 1);
        assert_eq!(s, vec![font::symbol_for(92, 1) as i32]);
    }

    #[test]
    fn font_switch() {
        let s = decode("\\frA", 1);
        assert_eq!(s, vec![2001]);
        let s = decode("\\fiA", 1);
        assert_eq!(s, vec![2051]);
        let s = decode("\\fsA", 1);
        assert_eq!(s, vec![2551]);
    }

    #[test]
    fn explicit_symbol_and_marker() {
        assert_eq!(decode("\\(501)", 1), vec![501]);
        assert_eq!(decode("\\(1234)", 2), vec![1234]);
        // \\m2 → 字符码 2 的标记字形
        assert_eq!(decode("\\m2", 1), vec![font::symbol_for(2, 1) as i32]);
        assert_eq!(decode("\\m12", 1), vec![font::symbol_for(12, 1) as i32]);
    }

    #[test]
    fn explicit_symbol_needs_its_own_backslash() {
        // 只有第一个 (nnn) 是转义；后续括号是普通文本
        assert_eq!(
            decode("\\(501)(502)", 1),
            vec![
                501,
                font::symbol_for(40, 1) as i32,
                font::symbol_for(53, 1) as i32,
                font::symbol_for(48, 1) as i32,
                font::symbol_for(50, 1) as i32,
                font::symbol_for(41, 1) as i32
            ]
        );
        // 连续转义才能串起多个字形号
        assert_eq!(decode("\\(501)\\(502)\\(503)", 1), vec![501, 502, 503]);
        // 缺少右括号时退回重处理该字符（GRSYDS: IF(TEXT(J:J).NE.')') J = J-1）
        assert_eq!(
            decode("\\(50x", 1),
            vec![50, font::symbol_for(b'x' as u32, 1) as i32]
        );
    }

    #[test]
    fn backspace_rewinds_one_previous_char() {
        let st = TextStyle {
            height: 21.0,
            ..Default::default()
        };
        // \b 扣掉「上一个字符」的位移 → 回到只画了 'a' 的位置
        let plain = layout("a", &st).advance.x;
        let back = layout("ab\\b", &st).advance.x;
        assert!(
            (back - plain).abs() < 1e-4,
            "\\b 应回退一个字符: {} vs {}",
            back,
            plain
        );
        assert!(layout("ab", &st).advance.x > back);
        let wplain = string_width("a", &st);
        let wback = string_width("ab\\b", &st);
        assert!(
            (wback - wplain).abs() < 1e-4,
            "GRLEN 也应处理 \\b: {} vs {}",
            wback,
            wplain
        );
    }

    #[test]
    fn greek() {
        // \ga → code 255 + INDEX('a')，'a' 在 GREEK 中是第 25 项（1-based）
        let s = decode("\\ga", 1);
        assert_eq!(s, vec![font::symbol_for(256 + 24, 1) as i32]);
        assert!(s[0] > 0);
        // \gV 不在希腊表内 → code 255
        assert_eq!(decode("\\gV", 1), vec![font::symbol_for(255, 1) as i32]);
    }

    #[test]
    fn layout_produces_strokes_and_bbox() {
        let st = TextStyle {
            height: 21.0, // 1 单位/网格
            ..Default::default()
        };
        let l = layout("A", &st);
        assert!(!l.path.is_empty(), "A 应产生笔画");
        // cap height = 21 → bbox 高约 21
        assert!(l.bbox.h() > 15.0 && l.bbox.h() < 25.0, "bbox={:?}", l.bbox);
        assert!(l.advance.x > 0.0);
        let l2 = layout("AB", &st);
        assert!(l2.bbox.w() > l.bbox.w());
        assert!(string_width("AB", &st) > string_width("A", &st));
    }

    #[test]
    fn center_layout_is_symmetric() {
        let st = TextStyle {
            height: 21.0,
            center: true,
            ..Default::default()
        };
        let l = layout("O", &st);
        let cx = (l.bbox.x0 + l.bbox.x1) * 0.5;
        assert!(cx.abs() < 1.0, "中心应近似为 0, got {}", cx);
    }

    #[test]
    fn subscript_shrinks() {
        let st = TextStyle {
            height: 21.0,
            ..Default::default()
        };
        let a = layout("x", &st).bbox.h();
        let b = layout("\\dx", &st).bbox.h();
        assert!(b < a, "下标应缩小: {} vs {}", b, a);
    }

    #[test]
    fn unknown_chars_become_space() {
        let s = decode("\u{1F600}", 1); // emoji
        assert_eq!(s, vec![font::symbol_for(32, 1) as i32]);
    }
}
