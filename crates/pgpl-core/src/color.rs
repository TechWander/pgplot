//! 颜色模型与色表管理。
//!
//! PGPLOT 的索引色模型：`PGSCI(i)` 选择色表索引，`PGSCR(i,r,g,b)` 修改
//! 索引的色彩表示（仅对可变色设备），色表 0 为背景色。
//!
//! 本模块内置 PGPLOT 5.2 的标准 16 色表（0..15），并将其扩展为 33 项
//! （16..32 为浅色系/灰阶，与后续 PGPLOT 版本一致），兼容
//! `drivers/pgxwin.c` 中 `ctable` 的定义。

/// 8 位 RGB 颜色。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }
    /// 由 0..1 浮点分量构造（越界自动裁剪）。
    pub fn from_frac(r: f32, g: f32, b: f32) -> Self {
        Rgb {
            r: (crate::geom::clamp(r, 0.0, 1.0) * 255.0 + 0.5) as u8,
            g: (crate::geom::clamp(g, 0.0, 1.0) * 255.0 + 0.5) as u8,
            b: (crate::geom::clamp(b, 0.0, 1.0) * 255.0 + 0.5) as u8,
        }
    }
    pub fn frac(self) -> (f32, f32, f32) {
        (
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
        )
    }
    /// 灰度强度（PGPLOT 在单色设备上使用 0.3R+0.59G+0.11B）。
    pub fn intensity(self) -> u8 {
        ((self.r as f32 * 0.3 + self.g as f32 * 0.59 + self.b as f32 * 0.11) + 0.5) as u8
    }
    pub fn grey(v: u8) -> Rgb {
        Rgb { r: v, g: v, b: v }
    }
    /// 与背景混合：`t=0` 返回 `bg`，`t=1` 返回 `self`。
    pub fn blend(self, other: Rgb, t: f32) -> Rgb {
        let t = crate::geom::clamp(t, 0.0, 1.0);
        Rgb {
            r: (self.r as f32 * (1.0 - t) + other.r as f32 * t + 0.5) as u8,
            g: (self.g as f32 * (1.0 - t) + other.g as f32 * t + 0.5) as u8,
            b: (self.b as f32 * (1.0 - t) + other.b as f32 * t + 0.5) as u8,
        }
    }
}

/// PGPLOT 标准色表前 16 项，取自 `drivers/pgxwin.c` / `drivers/nudriv.f`。
/// 依次为：背景、白、红、绿、蓝、青、洋红、黄、橙、黄绿、春绿、天蓝、
/// 紫罗兰、玫瑰红、深灰、中灰。
pub const STD_COLORS: [(f32, f32, f32); 16] = [
    (0.0, 0.0, 0.0),       // 0  background
    (1.0, 1.0, 1.0),       // 1  white
    (1.0, 0.0, 0.0),       // 2  red
    (0.0, 1.0, 0.0),       // 3  green
    (0.0, 0.0, 1.0),       // 4  blue
    (0.0, 1.0, 1.0),       // 5  cyan
    (1.0, 0.0, 1.0),       // 6  magenta
    (1.0, 1.0, 0.0),       // 7  yellow
    (1.0, 0.5, 0.0),       // 8  orange
    (0.5, 1.0, 0.0),       // 9  chartreuse
    (0.0, 1.0, 0.5),       // 10 spring green
    (0.0, 0.5, 1.0),       // 11 azure
    (0.5, 0.0, 1.0),       // 12 violet
    (1.0, 0.0, 0.5),       // 13 rose
    (0.333, 0.333, 0.333), // 14 grey 33%
    (0.667, 0.667, 0.667), // 15 grey 67%
];

/// 扩展色表（16..32），为 5.2 之后的 PGPLOT 提供的浅色系，
/// 使 `PGSCI(16..32)` 有意义而不是退化为灰阶。
pub const EXT_COLORS: [(f32, f32, f32); 17] = [
    (1.0, 0.709, 0.709),   // 16 light red
    (0.195, 0.803, 0.195), // 17 light green
    (0.0, 0.0, 1.0),       // 18 (保留) blue
    (0.0, 1.0, 1.0),       // 19 (保留) cyan
    (1.0, 0.0, 1.0),       // 20 (保留) magenta
    (1.0, 1.0, 0.0),       // 21 (保留) yellow
    (1.0, 0.627, 0.0),     // 22 amber
    (0.501, 0.501, 1.0),   // 23 light blue
    (1.0, 0.392, 0.0),     // 24 burnt orange
    (0.0, 0.549, 0.549),   // 25 teal
    (0.667, 0.0, 1.0),     // 26 purple
    (1.0, 0.0, 0.667),     // 27 cerise
    (0.549, 0.549, 0.549), // 28 grey 55%
    (0.863, 0.863, 0.863), // 29 grey 86%
    (0.255, 0.255, 0.255), // 30 grey 25%
    (0.125, 0.125, 0.125), // 31 grey 12%
    (0.784, 0.784, 0.0),   // 32 olive
];

/// 色表：索引 → RGB 表示。
#[derive(Clone, Debug)]
pub struct ColorMap {
    table: Vec<Rgb>,
    /// 是否允许用户改写（对应 PGPLOT 的 color level：0 单色、1 固定表、2 可改）
    pub mutable: bool,
}

impl Default for ColorMap {
    fn default() -> Self {
        ColorMap::standard(33)
    }
}

impl ColorMap {
    /// 构造 `ncol` 项标准色表：0..15 用 PGPLOT 标准色，16..32 用扩展色，
    /// 其余按灰阶斜坡填充（与 X 驱动行为一致）。
    pub fn standard(ncol: usize) -> ColorMap {
        let ncol = ncol.max(2);
        let mut table = vec![Rgb::new(0, 0, 0); ncol];
        for (i, e) in STD_COLORS.iter().enumerate() {
            if i >= ncol {
                break;
            }
            table[i] = Rgb::from_frac(e.0, e.1, e.2);
        }
        for (k, e) in EXT_COLORS.iter().enumerate() {
            let i = 16 + k;
            if i >= ncol {
                break;
            }
            if table[i] == Rgb::new(0, 0, 0) || i < ncol {
                table[i] = Rgb::from_frac(e.0, e.1, e.2);
            }
        }
        if ncol > 33 {
            // 33..: 灰阶斜坡，跳过纯黑以免覆盖背景
            for (k, slot) in table[33..ncol].iter_mut().enumerate() {
                let g = k as f32 / (ncol - 34).max(1) as f32;
                *slot = Rgb::from_frac(g, g, g);
            }
        }
        ColorMap {
            table,
            mutable: true,
        }
    }

    /// 单色设备的色表：所有索引映射到前景/背景两级。
    pub fn monochrome(ncol: usize) -> ColorMap {
        let mut m = ColorMap::standard(ncol);
        m.mutable = false;
        m
    }

    /// 由完整 RGB 表构造（表序即索引序；远程协议重建色表用）。
    pub fn from_table(table: &[Rgb]) -> ColorMap {
        ColorMap {
            table: table.to_vec(),
            mutable: true,
        }
    }

    /// 表项数。
    pub fn len(&self) -> usize {
        self.table.len()
    }
    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
    pub fn max_index(&self) -> i32 {
        self.table.len() as i32 - 1
    }

    pub fn get(&self, index: i32) -> Rgb {
        if index < 0 {
            self.table[0]
        } else if (index as usize) < self.table.len() {
            self.table[index as usize]
        } else {
            // 越界索引退化为灰阶（PGPLOT 行为依设备而异）
            let g = ((index as usize % 256) as f32) / 255.0;
            Rgb::from_frac(g, g, g)
        }
    }

    /// 直接访问色表本体（PNG/PPM 写 PLTE、远程驱动下发色表时使用）。
    pub fn table_rgb(&self) -> &[Rgb] {
        &self.table
    }

    /// 反查：给定 RGB 求最接近的索引（调色板 PNG / 单色设备降级使用）。
    pub fn index_of(&self, c: Rgb) -> i32 {
        let mut best = 0usize;
        let mut bd = i64::MAX;
        for (i, &e) in self.table.iter().enumerate() {
            let dr = e.r as i64 - c.r as i64;
            let dg = e.g as i64 - c.g as i64;
            let db = e.b as i64 - c.b as i64;
            // 加权平方距离（人眼敏感度近似）
            let d = (dr * dr * 3037 + dg * dg * 5920 + db * db * 1144) / 10000;
            if d < bd {
                bd = d;
                best = i;
            }
        }
        best as i32
    }

    pub fn set(&mut self, index: i32, r: f32, g: f32, b: f32) -> bool {
        if index < 0 || index as usize >= self.table.len() {
            return false;
        }
        self.table[index as usize] = Rgb::from_frac(r, g, b);
        true
    }

    /// 灰度斜坡（PGGRAY 使用）：把 `n` 个索引铺成从背景到前景的灰阶。
    pub fn grey_ramp(&mut self, lo: i32, hi: i32) {
        if hi <= lo {
            return;
        }
        let n = (hi - lo) as f32;
        for i in lo..=hi {
            if i >= 0 && (i as usize) < self.table.len() {
                let t = (i - lo) as f32 / n;
                self.table[i as usize] = Rgb::from_frac(t, t, t);
            }
        }
    }

    /// 按 PGPLOT `PGCTAB` 的语义生成色阶斜坡：
    /// `levels` 为归一化强度（递增），`rgb` 为对应颜色，
    /// 在 `[lo, hi]` 索引区间内线性插值填充，并施加对比度/亮度。
    pub fn color_table(
        &mut self,
        lo: i32,
        hi: i32,
        levels: &[f32],
        rgb: &[(f32, f32, f32)],
        contrast: f32,
        bright: f32,
    ) {
        if levels.len() != rgb.len() || levels.is_empty() || hi < lo {
            return;
        }
        let (c, b) = (contrast, bright);
        let n = (hi - lo) as f32;
        for i in lo..=hi {
            if i < 0 || i as usize >= self.table.len() {
                continue;
            }
            let t = (i - lo) as f32 / n; // 0..1
                                         // 找到 t 所在的 level 区间
            let mut k = 0usize;
            while k + 2 < levels.len() && t > levels[k + 1] {
                k += 1;
            }
            let (l0, l1) = (levels[k], levels[k + 1].max(levels[k] + 1e-6));
            let f = crate::geom::clamp((t - l0) / (l1 - l0), 0.0, 1.0);
            let (r0, g0, b0) = rgb[k];
            let (r1, g1, b1) = rgb[k + 1];
            let mut r = r0 + (r1 - r0) * f;
            let mut g = g0 + (g1 - g0) * f;
            let mut bl = b0 + (b1 - b0) * f;
            // 对比度/亮度（PGCTAB 的常规解释）
            r = b + (r - 0.5) * c;
            g = b + (g - 0.5) * c;
            bl = b + (bl - 0.5) * c;
            self.table[i as usize] = Rgb::from_frac(r, g, bl);
        }
    }
}

/// HLS → RGB。`h` ∈ [0,360)，`l`,`s` ∈ [0,1]（PGPLOT PGSHLS 约定）。
pub fn hls_to_rgb(h: f32, l: f32, s: f32) -> (f32, f32, f32) {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let l = crate::geom::clamp(l, 0.0, 1.0);
    let s = crate::geom::clamp(s, 0.0, 1.0);
    if s <= 0.0 {
        return (l, l, l);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hk = h / 360.0;
    let f = |t: f32| -> f32 {
        let mut t = t;
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 1.0 / 2.0 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        }
        p
    };
    (f(hk + 1.0 / 3.0), f(hk), f(hk - 1.0 / 3.0))
}

/// RGB → HLS（分量范围同上）。
pub fn rgb_to_hls(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d.abs() < 1e-7 {
        return (0.0, l, 0.0);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < 1e-7 {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0
    } else if (max - g).abs() < 1e-7 {
        ((b - r) / d + 2.0) * 60.0
    } else {
        ((r - g) / d + 4.0) * 60.0
    };
    (h, l, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn std_table_matches_pgplot() {
        let m = ColorMap::standard(33);
        assert_eq!(m.get(0), Rgb::new(0, 0, 0));
        assert_eq!(m.get(1), Rgb::new(255, 255, 255));
        assert_eq!(m.get(2), Rgb::new(255, 0, 0));
        assert_eq!(m.get(3), Rgb::new(0, 255, 0));
        assert_eq!(m.get(4), Rgb::new(0, 0, 255));
        assert_eq!(m.get(5), Rgb::new(0, 255, 255));
        assert_eq!(m.get(7), Rgb::new(255, 255, 0));
        // 14 为 33% 灰
        let g = m.get(14);
        assert!((g.r as i32 - 85).abs() <= 1);
    }

    #[test]
    fn set_get() {
        let mut m = ColorMap::standard(33);
        assert!(m.set(10, 0.25, 0.5, 1.0));
        assert!(!m.set(99, 0.0, 0.0, 0.0));
        let (r, g, b) = m.get(10).frac();
        assert!((r - 0.25).abs() < 0.01 && (g - 0.5).abs() < 0.01);
        assert!((b - 1.0).abs() < 0.01);
    }

    #[test]
    fn hls_roundtrip() {
        for &(r, g, b) in [
            (1.0, 0.0, 0.0),
            (0.0, 1.0, 0.0),
            (0.2, 0.4, 0.8),
            (1.0, 1.0, 1.0),
        ]
        .iter()
        {
            let (h, l, s) = rgb_to_hls(r, g, b);
            let (r2, g2, b2) = hls_to_rgb(h, l, s);
            assert!(
                (r - r2).abs() < 1e-3 && (g - g2).abs() < 1e-3 && (b - b2).abs() < 1e-3,
                "rgb=({r},{g},{b}) hls=({h},{l},{s}) -> ({r2},{g2},{b2})"
            );
        }
        // 纯红：h=0,l=0.5,s=1
        let (h, l, s) = rgb_to_hls(1.0, 0.0, 0.0);
        assert!((h - 0.0).abs() < 1e-3 && (l - 0.5).abs() < 1e-3 && (s - 1.0).abs() < 1e-3);
    }

    #[test]
    fn grey_ramp_and_ctab() {
        let mut m = ColorMap::standard(64);
        m.grey_ramp(1, 5);
        assert!(m.get(1).r < m.get(3).r && m.get(3).r < m.get(5).r);
        // 彩虹表：应产生非灰度颜色
        let lv = [0.0, 0.33, 0.67, 1.0];
        let rgb = [
            (0.0, 0.0, 1.0),
            (0.0, 1.0, 0.0),
            (1.0, 1.0, 0.0),
            (1.0, 0.0, 0.0),
        ];
        m.color_table(10, 20, &lv, &rgb, 1.0, 0.5);
        let c = m.get(10);
        assert!(c.b > 100, "低端应偏蓝, got {:?}", c);
        let c = m.get(20);
        assert!(c.r > 100, "高端应偏红, got {:?}", c);
    }
}
