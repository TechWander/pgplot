//! 颜色表管理：对应 `PGCTAB`/`PGSCR`/`PGSHLS`/`PGSCRN`/`PGCBKG`/`PGSCIR`/`PGSITF`。

use pgpl_core::color::{hls_to_rgb, Rgb};
use std::sync::OnceLock;

use crate::device::PlotDevice;
use crate::driver::Driver;

/// 颜色设置失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorErr {
    /// 索引超出设备允许范围
    IndexOutOfRange,
    /// 分量不在 0..=1
    ComponentOutOfRange,
}

impl<D: Driver> PlotDevice<D> {
    /// `PGCTAB`：用 RGB 三元组填充 `ci1..=ci2` 的色表。
    ///
    /// `r`/`g`/`b` 长度不足时按原版语义循环使用最后一项。
    pub fn ctab(
        &mut self,
        ci1: i32,
        ci2: i32,
        r: &[f32],
        g: &[f32],
        b: &[f32],
    ) -> Result<(), ColorErr> {
        let max = self.colors.max_index();
        if ci1 < 1 || ci2 < 1 || ci1 > max || ci2 > max {
            return Err(ColorErr::IndexOutOfRange);
        }
        if r.is_empty() || g.is_empty() || b.is_empty() {
            return Err(ColorErr::ComponentOutOfRange);
        }
        for (i, ci) in (ci1..=ci2).enumerate() {
            let pick = |v: &[f32]| v[i.min(v.len() - 1)].clamp(0.0, 1.0);
            let (rr, gg, bb) = (pick(r), pick(g), pick(b));
            if !(0.0..=1.0).contains(&rr)
                || !(0.0..=1.0).contains(&gg)
                || !(0.0..=1.0).contains(&bb)
            {
                return Err(ColorErr::ComponentOutOfRange);
            }
            self.colors.set(ci, rr, gg, bb);
        }
        Ok(())
    }

    /// `PGCOLR`（5.3 起的扩展，此处作为便利接口）：返回色表中与给定
    /// RGB 最接近的索引。搜索范围为整个色表（含 0 号背景位），不受
    /// `PGSCIR` 限制。
    pub fn colr(&mut self, r: f32, g: f32, b: f32) -> i32 {
        let c = Rgb::from_frac(r, g, b);
        self.colors.index_of(c)
    }

    /// `PGQTCOL`：查询色表项。索引 0 返回背景色。
    ///
    /// 色表以 8 bit/通道存储，因此返回值是写入值量化到 1/255 后的结果
    /// （原版 GRSCR 保存单精度三元组，误差 ≤ 0.004）。
    pub fn qtcol(&self, ci: i32) -> Option<(f32, f32, f32)> {
        if ci < 0 || ci > self.colors.max_index() {
            return None;
        }
        Some(self.colors.get(ci).frac())
    }

    /// `PGQCOL`：返回 `(可用颜色数, 最大索引)`。
    pub fn qcol(&self) -> (i32, i32) {
        let caps = self.drv.caps();
        if caps.color {
            (self.colors.len() as i32 - 1, self.colors.max_index())
        } else {
            (1, self.colors.max_index())
        }
    }

    /// `PGQCR`：当前颜色的 RGB 分量。
    pub fn qcr(&self) -> (f32, f32, f32) {
        self.colors.get(self.st.attrs.ci as i32).frac()
    }

    /// `PGCBKG`：设定背景色索引（影响 `PGGRAY` 与擦除色）。
    pub fn cbkg(&mut self, bg: i32) {
        let (r, g, b) = self.colors.get(bg.max(0)).frac();
        self.colors.set(0, r, g, b);
    }

    /// `PGQBKG`：背景色索引（原版返回颜色号；此处返回 0 号槽位的 RGB）。
    pub fn qbkg(&self) -> (f32, f32, f32) {
        self.colors.get(0).frac()
    }

    /// 背景灰度渐变：在 `lo..=hi` 之间生成线性灰阶。
    ///
    /// 注意：这不是原版 `PGGRAY`（那个是灰度图像例程，见
    /// [`crate::image`]），而是 `PGCTAB` 的一个便利包装。
    pub fn gray_ramp(&mut self, lo: i32, hi: i32) {
        self.colors.grey_ramp(lo, hi);
    }

    /// `PGSCR`：定义单个颜色索引的 RGB 分量（0..1）。
    ///
    /// 索引越界时同原版静默忽略（仅 `GRWARN`），返回 `false`。
    pub fn scr(&mut self, ci: i32, r: f32, g: f32, b: f32) -> bool {
        if ci < 0 || ci > self.colors.max_index() {
            self.warn("illegal color index requested");
            return false;
        }
        let bad = [r, g, b].iter().any(|v| !(0.0..=1.0).contains(v));
        if bad {
            self.warn("illegal color components requested");
        }
        self.colors
            .set(ci, r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
        true
    }

    /// `PGSHLS`：以 HLS 模型定义颜色索引。
    ///
    /// 注意 PGPLOT 的色相约定（红=120、绿=240、蓝=0），与标准
    /// HLS（红=0）差 120 度，对应 `GRXRGB`。
    pub fn shls(&mut self, ci: i32, h: f32, l: f32, s: f32) -> bool {
        let (r, g, b) = hls_to_rgb(h - 120.0, l, s);
        self.scr(ci, r, g, b)
    }

    /// `PGSCRN`：按颜色名设定色表项（原版读 `rgb.txt`）。
    ///
    /// 先查内建表，再查 `$PGPLOT_DIR/rgb.txt`。名字大小写不敏感。
    /// 未命中时返回 `false` 且不改变色表。
    pub fn scrn(&mut self, name: &str, ci: i32) -> bool {
        match color_rgb(name) {
            Some((r, g, b)) => self.scr(ci, r, g, b),
            None => {
                self.warn(&format!("PGSCRN: color `{}` not found", name.trim()));
                false
            }
        }
    }

    /// `PGQTBG`：文本背景颜色索引（0 = 透明）。
    pub fn qtbg(&self) -> i32 {
        self.st.attrs.text_bg as i32
    }

    /// `PGQCI` 范围查询用的色表长度。
    pub fn color_count(&self) -> usize {
        self.colors.len()
    }

    /// `PGSITF`：设定 `PGIMAG`/`PGGRAY` 使用的传递函数类型。
    ///
    /// 0=线性、1=对数、2=平方根；非法值照原版重置为 0 并报警。
    pub fn sitf(&mut self, itf: i32) -> bool {
        if !(0..=2).contains(&itf) {
            self.warn("PGSITF: argument must be 0, 1, or 2");
            self.st.transfer = 0;
            false
        } else {
            self.st.transfer = itf;
            true
        }
    }

    /// `PGQITF`。
    pub fn qitf(&self) -> i32 {
        self.st.transfer
    }

    /// 按传递函数把归一化值 `t`（0..=1，已完成截断）映射为颜色索引。
    ///
    /// 对应 `GRIMG1`/`GRIMG2` 的 `MODE` 分支（SFAC=65000）。
    pub fn transfer_index(&self, t: f32) -> i32 {
        let (lo, hi) = (self.st.ci_range.0 as f32, self.st.ci_range.1 as f32);
        let t = t.clamp(0.0, 1.0);
        match self.st.transfer {
            1 => {
                const SFAC: f32 = 65000.0;
                let v = (1.0 + SFAC * t).ln() / (1.0 + SFAC).ln();
                (lo + (hi - lo) * v).round() as i32
            }
            2 => (lo + (hi - lo) * t.sqrt()).round() as i32,
            _ => (lo + (hi - lo) * t).round() as i32,
        }
    }
}

/// 内建 X11 颜色名表（名称 → 0..255 的 RGB）。
///
/// 仅收录常用项；其余名字由 [`color_rgb`] 从 `$PGPLOT_DIR/rgb.txt` 读取。
pub const NAMED_COLORS: &[(&str, [u8; 3])] = &[
    ("black", [0, 0, 0]),
    ("white", [255, 255, 255]),
    ("red", [255, 0, 0]),
    ("green", [0, 255, 0]),
    ("blue", [0, 0, 255]),
    ("cyan", [0, 255, 255]),
    ("magenta", [255, 0, 255]),
    ("yellow", [255, 255, 0]),
    ("gray", [190, 190, 190]),
    ("grey", [190, 190, 190]),
    ("darkgray", [169, 169, 169]),
    ("lightgray", [211, 211, 211]),
    ("orange", [255, 165, 0]),
    ("pink", [255, 192, 203]),
    ("brown", [165, 42, 42]),
    ("purple", [160, 32, 240]),
    ("violet", [238, 130, 238]),
    ("indigo", [75, 0, 130]),
    ("gold", [255, 215, 0]),
    ("silver", [192, 192, 192]),
    ("bronze", [205, 127, 50]),
    ("salmon", [250, 128, 114]),
    ("coral", [255, 127, 80]),
    ("crimson", [237, 20, 61]),
    ("scarlet", [255, 36, 0]),
    ("tan", [210, 180, 140]),
    ("wheat", [245, 222, 179]),
    ("beige", [245, 245, 220]),
    ("ivory", [255, 255, 240]),
    ("azure", [240, 255, 255]),
    ("lime", [0, 255, 0]),
    ("teal", [0, 128, 128]),
    ("olive", [128, 128, 0]),
    ("navy", [0, 0, 128]),
    ("maroon", [176, 48, 96]),
    ("khaki", [240, 230, 140]),
    ("plum", [221, 160, 221]),
    ("orchid", [218, 112, 214]),
    ("olive drab", [107, 142, 35]),
    ("sky blue", [135, 206, 235]),
    ("sea green", [46, 139, 87]),
    ("firebrick", [178, 34, 34]),
    ("royal blue", [65, 105, 225]),
    ("steel blue", [70, 130, 180]),
    ("slate gray", [112, 128, 144]),
    ("forest green", [34, 139, 34]),
    ("spring green", [0, 255, 127]),
    ("turquoise", [64, 224, 208]),
    ("aquamarine", [127, 255, 212]),
];

/// 运行期追加的色名表项：名称 + 8 bit RGB。
type NamedColor = (String, [u8; 3]);

/// 运行期追加的颜色名（来自 `rgb.txt`）。
fn extra_colors() -> &'static std::sync::Mutex<Vec<NamedColor>> {
    static TABLE: OnceLock<std::sync::Mutex<Vec<NamedColor>>> = OnceLock::new();
    TABLE.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

/// 把颜色名解析为 0..=1 的 RGB 分量。
///
/// 查找顺序：内建表 → 已加载的 `rgb.txt` → 首次调用时尝试加载
/// `$PGPLOT_DIR/rgb.txt`（或同目录默认路径）。
pub fn color_rgb(name: &str) -> Option<(f32, f32, f32)> {
    let key = normalize_name(name);
    if key.is_empty() {
        return None;
    }
    for (n, v) in NAMED_COLORS {
        if normalize_name(n) == key {
            return Some(to_frac(v));
        }
    }
    {
        let guard = extra_colors().lock().ok()?;
        for (n, v) in guard.iter() {
            if normalize_name(n) == key {
                return Some(to_frac(v));
            }
        }
    }
    load_rgb_file();
    let guard = extra_colors().lock().ok()?;
    guard
        .iter()
        .find(|(n, _)| normalize_name(n) == key)
        .map(|(_, v)| to_frac(v))
}

fn to_frac(v: &[u8; 3]) -> (f32, f32, f32) {
    (
        v[0] as f32 / 255.0,
        v[1] as f32 / 255.0,
        v[2] as f32 / 255.0,
    )
}

/// 颜色名归一化：小写并去除空格/连字符/下划线。
fn normalize_name(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_'))
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// 解析 `$PGPLOT_DIR/rgb.txt`（X11 格式：`r g b ! name`）追加到查找表。
fn load_rgb_file() {
    let dir = std::env::var("PGPLOT_DIR").unwrap_or_default();
    if dir.is_empty() {
        return;
    }
    let path = std::path::Path::new(&dir).join("rgb.txt");
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let mut added: Vec<(String, [u8; 3])> = Vec::new();
    for line in text.lines() {
        let line = line.split('!').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace();
        let (Some(r), Some(g), Some(b)) = (it.next(), it.next(), it.next()) else {
            continue;
        };
        let (Ok(r), Ok(g), Ok(b)) = (r.parse::<u32>(), g.parse::<u32>(), b.parse::<u32>()) else {
            continue;
        };
        let name = it.collect::<Vec<_>>().join(" ");
        if name.is_empty() || r > 255 || g > 255 || b > 255 {
            continue;
        }
        added.push((name, [r as u8, g as u8, b as u8]));
    }
    if let Ok(mut guard) = extra_colors().lock() {
        guard.extend(added);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{Caps, Prim, RenderCtx};

    #[derive(Default)]
    struct Rec {
        prims: Vec<Prim>,
    }

    impl Driver for Rec {
        fn name(&self) -> &str {
            "REC"
        }
        fn caps(&self) -> Caps {
            Caps {
                color: true,
                max_ci: 32,
                ..Caps::default()
            }
        }
        fn page_size(&self) -> (u32, u32) {
            (400, 300)
        }
        fn dpi(&self) -> (f32, f32) {
            (80.0, 80.0)
        }
        fn submit(&mut self, p: &[Prim], _c: &RenderCtx<'_>) {
            self.prims.extend_from_slice(p);
        }
    }

    fn dev() -> PlotDevice<Rec> {
        let mut d = PlotDevice::new(Rec::default());
        d.open().unwrap();
        d
    }

    #[test]
    fn ctab_sets_range() {
        let mut d = dev();
        d.ctab(5, 7, &[0.0, 1.0], &[0.0, 0.0], &[1.0, 0.0]).unwrap();
        assert_eq!(d.qtcol(5), Some((0.0, 0.0, 1.0)));
        assert_eq!(d.qtcol(6), Some((1.0, 0.0, 0.0)));
        // 长度不足时重复最后一项
        assert_eq!(d.qtcol(7), Some((1.0, 0.0, 0.0)));
    }

    #[test]
    fn ctab_range_checks() {
        let mut d = dev();
        assert_eq!(
            d.ctab(0, 3, &[1.0], &[1.0], &[1.0]),
            Err(ColorErr::IndexOutOfRange)
        );
        assert_eq!(
            d.ctab(1, 99, &[1.0], &[1.0], &[1.0]),
            Err(ColorErr::IndexOutOfRange)
        );
        assert_eq!(
            d.ctab(1, 2, &[], &[1.0], &[1.0]),
            Err(ColorErr::ComponentOutOfRange)
        );
    }

    #[test]
    fn colr_finds_nearest() {
        let mut d = dev();
        // 标准色表：1=白 2=红 3=绿 4=蓝 5=青 6=洋红 7=黄
        assert_eq!(d.colr(1.0, 1.0, 1.0), 1);
        assert_eq!(d.colr(1.0, 0.0, 0.0), 2);
        assert_eq!(d.colr(0.0, 1.0, 0.0), 3);
        assert_eq!(d.colr(0.0, 0.0, 1.0), 4);
        assert_eq!(d.colr(0.0, 1.0, 1.0), 5);
        assert_eq!(d.colr(1.0, 0.0, 1.0), 6);
        assert_eq!(d.colr(0.0, 0.0, 0.0), 0, "纯黑命中背景槽位");
    }

    #[test]
    fn colr_respects_ci_range() {
        let mut d = dev();
        d.scir(5, 8);
        // 颜色索引范围只影响图像传递函数，不影响 PGCOLR 的搜索
        assert_eq!(d.colr(1.0, 0.0, 0.0), 2);
        let idx = d.transfer_index(1.0);
        assert!((5..=8).contains(&idx), "{idx}");
    }

    #[test]
    fn qcol_and_qcr() {
        let d = dev();
        let (n, mx) = d.qcol();
        assert_eq!(mx, 32);
        assert_eq!(n, 32);
        let (r, g, b) = d.qcr();
        assert_eq!((r, g, b), (1.0, 1.0, 1.0), "默认索引 1 为白");
    }

    #[test]
    fn gray_ramp() {
        let mut d = dev();
        d.gray_ramp(16, 32);
        let (r, _, _) = d.qtcol(16).unwrap();
        let (r2, _, _) = d.qtcol(32).unwrap();
        assert!(r < r2, "灰度应递增");
        assert!(r.abs() < 0.05);
    }

    #[test]
    fn scr_validates_index() {
        let mut d = dev();
        assert!(d.scr(9, 0.25, 0.5, 0.75));
        // 色表按 1/255 量化，故只能比对近似值
        let (r, g, b) = d.qtcol(9).unwrap();
        let q = 0.5 / 255.0 + 1e-6;
        assert!((r - 0.25).abs() <= q, "{r}");
        assert!((g - 0.5).abs() <= q, "{g}");
        assert!((b - 0.75).abs() <= q, "{b}");
        assert!(!d.scr(99, 1.0, 0.0, 0.0), "超出 max_ci");
        assert!(!d.scr(-1, 1.0, 0.0, 0.0));
    }

    #[test]
    fn shls_uses_pgplot_hue_convention() {
        let mut d = dev();
        // 原版文档：red = (120, 0.5, 1.0) -> (1, 0, 0)
        assert!(d.shls(8, 120.0, 0.5, 1.0));
        let (r, g, b) = d.qtcol(8).unwrap();
        assert!(
            (r - 1.0).abs() < 1e-3 && g.abs() < 1e-3 && b.abs() < 1e-3,
            "{r},{g},{b}"
        );
        // green = 240, blue = 0
        d.shls(9, 240.0, 0.5, 1.0);
        let (r, g, b) = d.qtcol(9).unwrap();
        assert!(r.abs() < 1e-3 && (g - 1.0).abs() < 1e-3 && b.abs() < 1e-3);
        d.shls(10, 0.0, 0.5, 1.0);
        let (r, g, b) = d.qtcol(10).unwrap();
        assert!(r.abs() < 1e-3 && g.abs() < 1e-3 && (b - 1.0).abs() < 1e-3);
        // 退化为灰阶
        d.shls(11, 60.0, 0.5, 0.0);
        let (r, g, b) = d.qtcol(11).unwrap();
        assert!((r - g).abs() < 1e-3 && (g - b).abs() < 1e-3);
    }

    #[test]
    fn scrn_resolves_names() {
        let mut d = dev();
        assert!(d.scrn("red", 6));
        assert_eq!(d.qtcol(6), Some((1.0, 0.0, 0.0)));
        assert!(d.scrn("  Sky Blue ", 7), "容忍空白");
        assert_eq!(
            d.qtcol(7).map(|v| (v.0 > 0.4, v.2 > 0.8)),
            Some((true, true))
        );
        assert!(!d.scrn("nosuchcolor", 8));
    }

    #[test]
    fn color_rgb_matches_named_table() {
        assert_eq!(color_rgb("Black"), Some((0.0, 0.0, 0.0)));
        assert_eq!(color_rgb("white"), Some((1.0, 1.0, 1.0)));
        assert!(color_rgb("").is_none());
    }

    #[test]
    fn bkg_roundtrip() {
        let mut d = dev();
        d.sci(2);
        let c = d.qcr();
        d.cbkg(2);
        assert_eq!(d.qbkg(), c);
    }

    #[test]
    fn sitf_validation() {
        let mut d = dev();
        assert_eq!(d.qitf(), 0, "默认线性");
        assert!(d.sitf(1));
        assert_eq!(d.qitf(), 1);
        // 非法值：报警并回到 0
        assert!(!d.sitf(9));
        assert_eq!(d.qitf(), 0);
    }

    #[test]
    fn transfer_functions_are_monotone() {
        let mut d = dev();
        d.scir(1, 32);
        for itf in 0..=2 {
            d.sitf(itf);
            let a = d.transfer_index(0.0);
            let m = d.transfer_index(0.5);
            let b = d.transfer_index(1.0);
            assert_eq!((a, b), (1, 32), "itf={itf}");
            assert!(m >= a && m <= b, "itf={itf} 中点越界: {m}");
            if itf == 0 {
                assert_eq!(m, 17, "线性中点");
            }
            if itf == 1 {
                assert!(m > 24, "对数函数应偏向高端: {m}");
            }
            if itf == 2 {
                assert!(m > 17 && m < 32, "平方根偏向高端: {m}");
            }
        }
    }

    #[test]
    fn transfer_index_clamps() {
        let mut d = dev();
        d.scir(1, 32);
        assert_eq!(d.transfer_index(-1.0), 1);
        assert_eq!(d.transfer_index(2.0), 32);
    }
}
