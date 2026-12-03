//! Hershey 向量字体：字形数据访问与字符码映射。
//!
//! 字形数据由 `tools/gen_font.py` 从 PGPLOT 5.2 的 `fonts/grfont.txt`
//! 提取为紧凑二进制表并内嵌（`assets/grfont.bin`，1642 个字形），
//! 因此本库运行期不需要 `$PGPLOT_DIR/grfont.dat`。
//!
//! 字符码 → 字形号映射直接取自 PGPLOT `src/grsymk.f`
//! （见 [`crate::gen::hershey_map`]），保证与原版字体选择行为一致：
//!
//! * 0..31   —— 图形标记（graph markers）
//! * 32..127 —— US-ASCII
//! * 128..255 —— ISO Latin-1 上半区
//! * 256..303 —— 希腊字母（`\gX` 转义使用）

/// 由 `tools/gen_font.py` 自动生成的映射表。
#[path = "gen/hershey_map.rs"]
pub mod hershey_map;

use std::sync::OnceLock;

const FONT_BIN: &[u8] = include_bytes!("../assets/grfont.bin");

/// 抬笔标记（Hershey 数据约定）。
pub const PEN_UP: i8 = -64;
/// 字形结束标记。
pub const PEN_END: i8 = -64;

/// 字体 1: Normal（Hershey SIMPLE / 单笔画）。
pub const FONT_NORMAL: u8 = 1;
/// 字体 2: Roman（Hershey COMPLEX Roman）。
pub const FONT_ROMAN: u8 = 2;
/// 字体 3: Italic（Hershey ITALIC）。
pub const FONT_ITALIC: u8 = 3;
/// 字体 4: Script（Hershey SCRIPT）。
pub const FONT_SCRIPT: u8 = 4;

// PGPLOT 转义序列使用的特殊字形号（src/grsyds.f）。
/// `\A` —— 埃米符号 Å
pub const SYM_ANGSTROM: u16 = 2078;
/// `\x` —— 乘号 ×（font 1 使用 727，其余 2235）
pub const SYM_TIMES: u16 = 2235;
pub const SYM_TIMES_SIMPLE: u16 = 727;
/// `\.` —— 居中点 ·（font 1 使用 729，其余 2236）
pub const SYM_CDOT: u16 = 2236;
pub const SYM_CDOT_SIMPLE: u16 = 729;

/// 希腊字母表（src/grsyds.f 中的 GREEK 参数），用于 `\g<x>` 转义。
const GREEK: &str = "ABGDEZYHIKLMNCOPRSTUFXQWabgdezyhiklmncoprstufxqw";

/// 一个已解析的字形。坐标以“字形网格单位”表示（约 ±49），
/// 约定与 PGPLOT `GRSYXD` 相同：x 向右、y 向上，(0,0) 在字符中心。
#[derive(Copy, Clone, Debug)]
pub struct Glyph<'a> {
    /// [ymin, ybaseline, ymax, xmin, xmax]
    pub extents: [i8; 5],
    /// 扁平化的 (x, y) 序列，含 (-64, 0) 抬笔与 (-64, -64) 结束标记。
    pub coords: &'a [i8],
}

/// 一段连续的笔画（不带抬笔标记）。
#[derive(Copy, Clone, Debug)]
pub struct Stroke<'a> {
    flat: &'a [i8],
}

impl<'a> Stroke<'a> {
    pub fn len(&self) -> usize {
        self.flat.len() / 2
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn iter(&self) -> impl Iterator<Item = (i8, i8)> + '_ {
        self.flat
            .chunks(2)
            .map(|c| (c[0], c.get(1).copied().unwrap_or(0)))
    }
}

impl<'a> Glyph<'a> {
    /// 坐标对数量（含标记）。
    pub fn len(&self) -> usize {
        self.coords.len() / 2
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn x(&self, i: usize) -> i8 {
        self.coords[2 * i]
    }
    pub fn y(&self, i: usize) -> i8 {
        self.coords[2 * i + 1]
    }
    /// 笔画宽度（网格单位），PGPLOT 用它决定字符步进。
    pub fn width(&self) -> i32 {
        (self.extents[4] - self.extents[3]) as i32
    }
    /// 大写字母高度（基线到顶）。
    pub fn cap_height(&self) -> i32 {
        (self.extents[2] - self.extents[1]) as i32
    }

    /// 把字形拆分为若干笔画（在抬笔 (-64,0) 处断开，遇 (-64,-64) 结束）。
    /// 返回的切片覆盖原始内嵌数据，零拷贝。
    pub fn strokes(&self) -> Vec<Stroke<'a>> {
        let mut out = Vec::new();
        let mut start: Option<usize> = None;
        let mut end = self.len();
        for i in 0..self.len() {
            let (x, y) = (self.x(i), self.y(i));
            if x == PEN_UP && y == PEN_END {
                end = i; // 结束标记不计入笔画
                break;
            }
            if x == PEN_UP {
                if let Some(s) = start.take() {
                    out.push(Stroke {
                        flat: &self.coords[s * 2..i * 2],
                    });
                }
            } else if start.is_none() {
                start = Some(i);
            }
        }
        if let Some(s) = start {
            out.push(Stroke {
                flat: &self.coords[s * 2..end * 2],
            });
        }
        out
    }
}

struct FontTable {
    /// 字形号（升序）
    ids: Vec<u32>,
    /// 对应数据偏移
    offs: Vec<u32>,
}

static FONT: OnceLock<FontTable> = OnceLock::new();

fn parse_font() -> FontTable {
    let d = FONT_BIN;
    assert!(d.len() > 12 && &d[0..4] == b"GPLF", "grfont.bin 魔数损坏");
    let version = u32::from_le_bytes([d[4], d[5], d[6], d[7]]);
    let count = u32::from_le_bytes([d[8], d[9], d[10], d[11]]) as usize;
    assert_eq!(version, 1, "不支持的 grfont.bin 版本 {}", version);
    let mut ids = Vec::with_capacity(count);
    let mut offs = Vec::with_capacity(count);
    for i in 0..count {
        let b = 12 + i * 8;
        ids.push(u32::from_le_bytes([d[b], d[b + 1], d[b + 2], d[b + 3]]));
        offs.push(u32::from_le_bytes([d[b + 4], d[b + 5], d[b + 6], d[b + 7]]));
    }
    FontTable { ids, offs }
}

/// 内嵌字形表的字形数量。
pub fn glyph_count() -> usize {
    FONT.get_or_init(parse_font).ids.len()
}

/// 按 Hershey 字形号取字形；未定义返回 `None`。
pub fn glyph(symbol: u16) -> Option<Glyph<'static>> {
    let f = FONT.get_or_init(parse_font);
    let i = f.ids.binary_search(&(symbol as u32)).ok()?;
    let o = f.offs[i] as usize;
    let d = FONT_BIN;
    if o + 7 > d.len() {
        return None;
    }
    let mut extents = [0i8; 5];
    for (k, slot) in extents.iter_mut().enumerate() {
        *slot = d[o + k] as i8;
    }
    let npts = u16::from_le_bytes([d[o + 5], d[o + 6]]) as usize;
    let s = o + 7;
    let e = s + npts * 2;
    if e > d.len() {
        return None;
    }
    // 字形坐标在生成时即写为补码有符号字节，这里仅重新解释类型
    // （u8 与 i8 大小/对齐相同，不产生 UB）。
    let raw = &d[s..e];
    let coords: &'static [i8] =
        unsafe { std::slice::from_raw_parts(raw.as_ptr() as *const i8, raw.len()) };
    Some(Glyph { extents, coords })
}

/// 字符码 + 字体 → Hershey 字形号。`code` 超出 0..303 或字体未定义时返回 0。
pub fn symbol_for(code: u32, font: u8) -> u16 {
    let font = font.clamp(1, 4) as usize - 1;
    if code >= hershey_map::HERSHEY_MAP.len() as u32 {
        return 0;
    }
    hershey_map::HERSHEY_MAP[code as usize][font]
}

/// `\gX` 转义：拉丁字母 → 希腊字母字形号偏移对应的字符码（256..303）。
pub fn greek_code(letter: char) -> Option<u32> {
    Some(GREEK.find(letter)? as u32 + 256)
}

/// 表观字符高度（网格单位）：PGPLOT 约定一个字符单元格高约 25 单位，
/// 大写高 21 单位（ymax=12, ybase=-9）。这里以 21 作为“字高”基准，
/// 使得 `PGCH(0.05)` 得到约 5% 页高的大写高度。
pub const CAP_HEIGHT_UNITS: f32 = 21.0;
/// 完整单元格高度（含降部），用于行距计算。
pub const CELL_HEIGHT_UNITS: f32 = 28.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_table_loads() {
        assert_eq!(glyph_count(), 1642);
    }

    #[test]
    fn glyph_capital_a() {
        // Hershey 501 = COMPLEX Roman 'A'：两条斜线 + 横杠 = 3 笔画
        let g = glyph(501).expect("字形 501 应存在");
        assert_eq!(g.extents, [-16, -9, 12, -9, 9]);
        let strokes = g.strokes();
        assert_eq!(strokes.len(), 3, "A 应有 3 笔, got {:?}", strokes);
        assert_eq!(g.width(), 18);
    }

    #[test]
    fn strokes_split_on_pen_up() {
        let g = glyph(841).unwrap(); // 方形标记
        let s = g.strokes();
        assert_eq!(s.len(), 1);
        assert!(s[0].len() >= 4);
        assert_eq!(s[0].iter().count(), s[0].len());
    }

    #[test]
    fn ascii_mapping_matches_pgplot() {
        // 'A' (65) → font1:501, font2:2001, font3:2051, font4:2551
        assert_eq!(symbol_for(65, 1), 501);
        assert_eq!(symbol_for(65, 2), 2001);
        assert_eq!(symbol_for(65, 3), 2051);
        assert_eq!(symbol_for(65, 4), 2551);
        // '0' (48) → 700 / 2200 / 2750 / 2750
        assert_eq!(symbol_for(48, 1), 700);
        assert_eq!(symbol_for(48, 2), 2200);
        // 空白
        assert_eq!(symbol_for(32, 1), 699);
        // Latin-1 高区有定义：255 → ÿ 对应字形 625
        assert_eq!(symbol_for(255, 1), 625);
        // 超出表范围
        assert_eq!(symbol_for(304, 1), 0);
    }

    #[test]
    fn greek_escape() {
        // GRSYDS：code = 255 + INDEX(GREEK, letter)，'A' 是首项 → 256 (alpha)
        assert_eq!(greek_code('A'), Some(256));
        assert_eq!(symbol_for(256, 1), 527, "alpha 字形应为 527");
        assert_eq!(greek_code('p'), Some(256 + GREEK.find('p').unwrap() as u32));
        let sym = symbol_for(greek_code('a').unwrap(), 1);
        assert!(sym > 0, "小写 a 的希腊字形应已定义");
        assert!(glyph(sym).is_some(), "字形 {} 应存在于内嵌表", sym);
        // 不在表内的字母：GRSYDS 取 code 255
        assert_eq!(greek_code('V'), None);
    }
}
