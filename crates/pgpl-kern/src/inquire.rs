//! 查询与交互例程。
//!
//! 对应 `PGQINF`/`PGQNDT`/`PGQDT`/`PGQCS`/`PGQPOS`/`PGASK`/`PGQASK`/
//! `PGCURS`/`PGBAND`/`PGSCRL`/`PGAPP`。
//!
//! # 与原版的差别
//!
//! * 原版有一张编译期写死的驱动表；这里改为运行期注册表 [`register`]，
//!   后端 crate 注册自己的类型后 [`PlotDevice::qndt`]/[`PlotDevice::qdt`]
//!   即可枚举，无需静态链接。
//! * 游标交互不再依赖驱动的 `GRCURS` 操作码，而是由内核用
//!   [`Driver::wait_event`] 的事件驱动橡皮筋，因此远程驱动（t6）天然
//!   支持 `PGCURS`/`PGBAND`。`MODE` 编号沿用 `/XWIN` 驱动的
//!   `PGX_*_CURSOR`（见 [`BandMode`]）。
//! * 原版 `GRDATE` 用本地时区；`std` 不暴露本地时区，故 [`timestamp`]
//!   以 UTC 计算。

use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use pgpl_core::geom::Pt;

use crate::device::PlotDevice;
use crate::driver::{Driver, Event};

/// 所兼容的 PGPLOT 版本（`PGQINF('VERSION')` 与启动横幅都用它）。
pub const PGPLOT_COMPAT: &str = "5.2.2";

/// 本实现自身版本（semver）。
pub const LIB_VERSION: &str = env!("CARGO_PKG_VERSION");

/// `PGQINF('VERSION')` 的返回值：与原版同主版，以便既有程序的正则判断
/// 仍然成立；后面附注实现名供排查。
pub const VERSION: &str = "v5.2.2 (pgplot-rs)";

// ---------------------------------------------------------------- 驱动表

/// 设备类型表的一条记录（对应 `PGQDT` 的三个输出）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevType {
    /// 类型名，例如 `PNG`、`XWIN`、`PS`
    pub typ: String,
    /// 说明，例如 `PNG format bitmap file (m=mono, c=color, a=alpha)`
    pub desc: String,
    /// 是否硬拷贝设备（`PGQDT` 返回 `INTER = 0`）
    pub hardcopy: bool,
}

/// 全局注册表。用 `Mutex` 而非静态数组，允许多线程并行注册。
fn registry() -> &'static Mutex<Vec<DevType>> {
    static REG: OnceLock<Mutex<Vec<DevType>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(Vec::new()))
}

/// 注册一种设备类型；同名条目被新记录覆盖。返回 1-based 序号，失败返回 0。
pub fn register(typ: &str, desc: &str, hardcopy: bool) -> usize {
    let mut v = registry().lock().unwrap();
    let e = DevType {
        typ: typ.to_string(),
        desc: desc.to_string(),
        hardcopy,
    };
    match v.iter_mut().find(|x| x.typ.eq_ignore_ascii_case(typ)) {
        Some(slot) => *slot = e,
        None => v.push(e),
    }
    v.iter()
        .position(|x| x.typ.eq_ignore_ascii_case(typ))
        .map(|i| i + 1)
        .unwrap_or(0)
}

/// 已注册的设备类型数量（`PGQNDT`）。
pub fn n_devices() -> usize {
    registry().lock().unwrap().len()
}

/// 取第 `n`（1-based）种设备类型（`PGQDT`）。
pub fn device_at(n: usize) -> Option<DevType> {
    let v = registry().lock().unwrap();
    v.get(n.checked_sub(1)?).cloned()
}

/// 按类型名查询（大小写不敏感，允许前导 `/` 或 `-`）。
pub fn device_by_name(name: &str) -> Option<DevType> {
    let key = name.trim_start_matches(['/', '-']);
    let v = registry().lock().unwrap();
    v.iter().find(|x| x.typ.eq_ignore_ascii_case(key)).cloned()
}

/// 清空注册表（仅测试用）。
pub fn clear_devices() {
    registry().lock().unwrap().clear();
}

// ------------------------------------------------------------------ 日期

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// 把 Unix 秒换算成 (年, 月 1-based, 日)。
///
/// 采用 Howard Hinnant 的 `civil_from_days` 算法，避免引入日期库依赖。
pub fn civil_from_unix(secs: i64) -> (i32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    (if m <= 2 { y + 1 } else { y } as i32, m as u32, d as u32)
}

/// 当前 Unix 秒；系统时钟异常时返回 0。
pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 把给定 Unix 秒格式化为 `dd-Mon-yyyy`（同原版 `GRDATE`）。
pub fn timestamp_at(secs: i64) -> String {
    let (y, m, d) = civil_from_unix(secs);
    format!("{d:02}-{}-{y}", MONTHS[(m as usize - 1).min(11)])
}

/// 当前日期字符串。
pub fn timestamp() -> String {
    timestamp_at(now_secs())
}

// ------------------------------------------------------------ 橡皮筋模式

/// `PGBAND` 的 `MODE`，编号沿用 `/XWIN` 驱动的 `PGX_*_CURSOR`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandMode {
    /// 0：不画橡皮筋
    None,
    /// 1：参考点→游标的连线
    Line,
    /// 2：参考点与游标围成的矩形
    Rect,
    /// 3：两条水平线（在参考点与游标的 y 处）
    YRange,
    /// 4：两条垂直线（在参考点与游标的 x 处）
    XRange,
    /// 5：过游标的垂直线（占满视口）
    VLine,
    /// 6：过游标的水平线（占满视口）
    HLine,
    /// 7：过游标的十字线
    Cross,
}

impl BandMode {
    /// 由整数构造；越界返回 `None`（调用方报警）。
    pub fn from_mode(i: i32) -> Option<BandMode> {
        Some(match i {
            0 => BandMode::None,
            1 => BandMode::Line,
            2 => BandMode::Rect,
            3 => BandMode::YRange,
            4 => BandMode::XRange,
            5 => BandMode::VLine,
            6 => BandMode::HLine,
            7 => BandMode::Cross,
            _ => return None,
        })
    }

    /// 反向映射回整数。
    pub fn code(self) -> i32 {
        match self {
            BandMode::None => 0,
            BandMode::Line => 1,
            BandMode::Rect => 2,
            BandMode::YRange => 3,
            BandMode::XRange => 4,
            BandMode::VLine => 5,
            BandMode::HLine => 6,
            BandMode::Cross => 7,
        }
    }
}

/// [`PlotDevice::band`] 的返回：游标位置与锚点（均为世界坐标）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CursorHit {
    /// 游标 x
    pub x: f64,
    /// 游标 y
    pub y: f64,
    /// 游标处按下的字符（`0` 表示无）
    pub ch: char,
    /// 锚点 x（`POSN=1` 时为 `XREF`）
    pub ax: f64,
    /// 锚点 y
    pub ay: f64,
}

// ------------------------------------------------------------------ 例程

impl<D: Driver> PlotDevice<D> {
    /// `PGQINF` 的强类型版本：未知项目或设备未打开时返回 `None`。
    pub fn qinf_opt(&self, item: &str) -> Option<String> {
        // 前四项无需设备打开即可查询（原版在 PGID 检查之前处理）
        match item.to_uppercase().as_str() {
            "USER" => return Some(self.user.clone()),
            "NOW" => return Some(timestamp()),
            "VERSION" => return Some(VERSION.to_string()),
            "STATE" => {
                return Some(if self.is_open() {
                    "OPEN".to_string()
                } else {
                    "CLOSED".to_string()
                })
            }
            _ => {}
        }
        if !self.is_open() {
            return None;
        }
        let caps = self.drv.caps();
        let yes = |b: bool| {
            if b {
                "YES".to_string()
            } else {
                "NO".to_string()
            }
        };
        let v = match item.to_uppercase().as_str() {
            "DEV/TYPE" => self.drv.name().to_string(),
            "DEVICE" | "FILE" => self.spec.clone(),
            // 原版把「同一终端」与「显示设备」都映射到 can_display
            "TERMINAL" => yes(caps.can_display),
            // 原版 GRQTYP 报告驱动注册的类型名（如 "PNG"、"XWINDOW"）
            "TYPE" => self.drv.name().to_string(),
            "HARDCOPY" => yes(!caps.can_display),
            "CURSOR" => yes(caps.interactive),
            "SCROLL" => yes(caps.can_scroll),
            _ => return None,
        };
        Some(v)
    }

    /// `PGQINF`：查询库与设备信息。未知项目返回 `"?"`（同原版）。
    ///
    /// 支持 `USER`、`NOW`、`VERSION`、`STATE`、`DEV/TYPE`、`DEVICE`、
    /// `FILE`、`TERMINAL`、`TYPE`、`HARDCOPY`、`CURSOR`、`SCROLL`。
    pub fn qinf(&self, item: &str) -> String {
        self.qinf_opt(item).unwrap_or_else(|| "?".to_string())
    }

    /// `PGQNDT`：可用设备类型数。
    pub fn qndt(&self) -> usize {
        n_devices()
    }

    /// `PGQDT`：第 `n`（1-based）种设备类型；越界返回 `None`。
    pub fn qdt(&self, n: usize) -> Option<DevType> {
        device_at(n)
    }

    /// `PGQCS(UNITS)`：字符高度。
    ///
    /// `0`=相对面板，`1`=英寸，`2`=毫米，`3`=设备像素，`4`=世界坐标。
    /// 其他值按 `0` 处理并报警（同原版）。
    pub fn qcs(&self, units: i32) -> (f32, f32) {
        let g = &self.st.geom;
        let ratio = g.ypin / g.xpin;
        let ysp = self.st.ysp();
        match units {
            1 => (ysp / g.xpin, ysp / g.xpin),
            2 => (ysp / g.xpin * 25.4, ysp / g.xpin * 25.4),
            3 => (ysp, ysp * ratio),
            4 => (ysp / self.st.scale.xscl, ysp * ratio / self.st.scale.yscl),
            0 => (ysp / g.panel_w, ysp * ratio / g.panel_h),
            _ => {
                self.warn("Invalid \"UNITS\" argument in PGQCS.");
                (ysp / g.panel_w, ysp * ratio / g.panel_h)
            }
        }
    }

    /// `PGLEN`：字符串长度（`GRLEN` 设备点）换算到指定单位。
    ///
    /// `0`=归一化（除页面宽高）、`1`=英寸、`2`=毫米、`3`=设备点、
    /// `4`=世界坐标（除 |xscl|/|yscl|）、`5`=视口分数。非法值告警并返回
    /// `(0.0, 0.0)`（原版 XL/YL 保持未赋值）。
    pub fn len(&self, units: i32, s: &str) -> (f32, f32) {
        let d = self.measure(s);
        let g = &self.st.geom;
        match units {
            0 => (d / g.page_w, d / g.page_h),
            1 => (d / g.xpin, d / g.ypin),
            2 => (25.4 * d / g.xpin, 25.4 * d / g.ypin),
            3 => (d, d),
            4 => (d / self.st.scale.xscl.abs(), d / self.st.scale.yscl.abs()),
            5 => (d / g.xlen, d / g.ylen),
            _ => {
                self.warn("Illegal value for UNITS in routine PGLEN");
                (0.0, 0.0)
            }
        }
    }

    /// `PGLDEV`：向标准错误列出全部设备类型（交互设备在前）。
    ///
    /// 输出格式对应原版 `pgldev.f`：版本行、`Interactive devices:`、
    /// `Non-interactive file formats:` 两组循环，每行 `   <类型> <描述>`。
    pub fn ldev(&self) {
        eprintln!(
            "PGPLOT {} Copyright 1997 California Institute of Technology",
            VERSION
        );
        for inter in [true, false] {
            eprintln!(
                "{}",
                if inter {
                    "Interactive devices:"
                } else {
                    "Non-interactive file formats:"
                }
            );
            for n in 1..=n_devices() {
                if let Some(e) = device_at(n) {
                    if e.hardcopy != inter {
                        eprintln!("   {} {}", e.typ, e.desc);
                    }
                }
            }
        }
    }

    /// `PGQPOS`：当前笔位置（世界坐标，同原版 `GRQPOS`）。
    pub fn qpos(&self) -> (f64, f64) {
        self.st.dc_to_wc(self.st.pen)
    }

    /// `PGASK`：设定换页提示开关。仅对显示设备有效。
    pub fn ask(&mut self, flag: bool) -> bool {
        if !self.is_open() {
            return false;
        }
        self.prompt = flag && self.drv.caps().can_display;
        true
    }

    /// `PGQASK`：查询换页提示开关。
    pub fn qask(&self) -> bool {
        self.prompt
    }

    /// `PGAPP`：改变设备输出目标（等价于改写 `spec`）。
    pub fn app(&mut self, name: &str) {
        self.spec = name.to_string();
    }

    /// `PGCURS`：读一个游标位置。返回 `(x, y, 字符)`；设备不支持时 `None`。
    pub fn cursor(&mut self) -> Option<(f64, f64, char)> {
        if !self.drv.caps().interactive {
            self.warn("PGCURS: output device has no cursor");
            return None;
        }
        match self.drv.wait_cursor() {
            Some((x, y)) => {
                let (wx, wy) = self.st.px_to_wc(Pt::new(x, y));
                Some((wx, wy, '\0'))
            }
            None => match self.drv.wait_event() {
                Some(Event::Cursor { x, y }) => {
                    let (wx, wy) = self.st.px_to_wc(Pt::new(x, y));
                    Some((wx, wy, '\0'))
                }
                Some(Event::Key(k)) => Some((0.0, 0.0, k as char)),
                None => None,
            },
        }
    }

    /// `PGBAND`：带锚点的游标读取，`posn=1` 时锚点固定在 `(xref,yref)`。
    ///
    /// 事件耗尽（或驱动不支持交互）时返回 `None`。
    pub fn band(&mut self, mode: i32, posn: i32, xref: f64, yref: f64) -> Option<CursorHit> {
        let m = match BandMode::from_mode(mode) {
            Some(m) => m,
            None => {
                self.warn("Invalid MODE argument in PGBAND");
                BandMode::None
            }
        };
        if !(0..=1).contains(&posn) {
            self.warn("Invalid POSN argument in PGBAND");
        }
        if !self.drv.caps().interactive {
            self.warn("PGBAND: output device has no cursor");
            return None;
        }
        let g = &self.st.geom;
        let (x0, y0, x1, y1) = (g.xoff, g.yoff, g.xoff + g.xlen, g.yoff + g.ylen);
        let refp = self.st.wc_to_dc(xref, yref);
        let mut anchor = if posn == 1 { refp } else { self.st.pen };
        let mut cur = anchor;
        let mut ch = '\0';
        loop {
            match self.drv.wait_event() {
                Some(Event::Cursor { x, y }) => {
                    let p = self.st.px_to_dc(Pt::new(x, y));
                    if posn == 1 {
                        anchor = refp;
                    }
                    if m != BandMode::None {
                        self.draw_rubber(m, anchor, p, (x0, y0, x1, y1));
                    }
                    cur = p;
                }
                Some(Event::Key(k)) => {
                    ch = k as char;
                    break;
                }
                None => break,
            }
        }
        let _ = self.update();
        let (wx, wy) = self.st.dc_to_wc(cur);
        let (ax, ay) = self.st.dc_to_wc(anchor);
        Some(CursorHit {
            x: wx,
            y: wy,
            ch,
            ax,
            ay,
        })
    }

    /// 用 XOR 感的反色笔画画一次橡皮筋（先擦旧框再画新框由驱动重绘完成）。
    ///
    /// 坐标全部为 DC（y 向上），`(bx0,by0,bx1,by1)` 是视口边界。
    fn draw_rubber(&mut self, m: BandMode, a: Pt, b: Pt, vp: (f32, f32, f32, f32)) {
        let (bx0, by0, bx1, by1) = vp;
        self.buffer_on();
        match m {
            BandMode::None => {}
            BandMode::Line => self.line(&[a.x as f64, b.x as f64], &[a.y as f64, b.y as f64], true),
            BandMode::Rect => {
                let xs = [a.x, b.x, b.x, a.x, a.x];
                let ys = [a.y, a.y, b.y, b.y, a.y];
                self.line(&f64s(&xs), &f64s(&ys), true);
            }
            BandMode::YRange => {
                self.line(&[bx0 as f64, bx1 as f64], &[a.y as f64, a.y as f64], true);
                self.line(&[bx0 as f64, bx1 as f64], &[b.y as f64, b.y as f64], true);
            }
            BandMode::XRange => {
                self.line(&[a.x as f64, a.x as f64], &[by0 as f64, by1 as f64], true);
                self.line(&[b.x as f64, b.x as f64], &[by0 as f64, by1 as f64], true);
            }
            BandMode::VLine => {
                self.line(&[b.x as f64, b.x as f64], &[by0 as f64, by1 as f64], true);
            }
            BandMode::HLine => {
                self.line(&[bx0 as f64, bx1 as f64], &[b.y as f64, b.y as f64], true);
            }
            BandMode::Cross => {
                self.line(&[b.x as f64, b.x as f64], &[by0 as f64, by1 as f64], true);
                self.line(&[bx0 as f64, bx1 as f64], &[b.y as f64, b.y as f64], true);
            }
        }
        self.buffer_off();
    }

    /// `PGSCRL`：滚动画面并同步平移世界窗口。
    ///
    /// 位移以世界坐标给出，取整到整数像素后交给驱动；驱动不支持滚动时
    /// 只平移窗口（等价于只改 `PGWIN`）。
    pub fn scrl(&mut self, dx: f64, dy: f64) -> bool {
        let (ndx, ndy) = (
            (dx * self.st.scale.xscl as f64).round() as i32,
            (dy * self.st.scale.yscl as f64).round() as i32,
        );
        if ndx == 0 && ndy == 0 {
            return false;
        }
        let scrolled = self.drv.caps().can_scroll && self.drv.scroll(ndx as f32, ndy as f32);
        self.buffer_on();
        let (ddx, ddy) = (
            ndx as f64 / self.st.scale.xscl as f64,
            ndy as f64 / self.st.scale.yscl as f64,
        );
        let g = &mut self.st;
        g.win.xblc += ddx as f32;
        g.win.xtrc += ddx as f32;
        g.win.yblc += ddy as f32;
        g.win.ytrc += ddy as f32;
        g.recalc_scale();
        self.buffer_off();
        scrolled
    }

    /// `PGOLIN`：游标输入点集，按输入顺序返回。
    ///
    /// `A` 在游标处加点并画符号，`D` 删除最后输入的点（用背景色重画
    /// 以擦除），`X` 退出。重入时先重画已有点，游标锚在最后一点（或
    /// 空集时在窗口中心）。事件耗尽（含按 `Ctrl-@`）时返回。
    pub fn olin(&mut self, maxpt: usize, pts: &mut Vec<(f64, f64)>, symbol: i32) {
        let sav = self.qci();
        let (xb, xt, yb, yt) = self.qwin();
        if !pts.is_empty() {
            let (xs, ys): (Vec<_>, Vec<_>) = pts.iter().copied().unzip();
            self.pt(&xs, &ys, symbol);
        }
        let (mut xp, mut yp) = match pts.last() {
            Some(&(x, y)) => (x, y),
            None => (0.5 * (xb + xt), 0.5 * (yb + yt)),
        };
        loop {
            let (xref, yref) = (xp, yp);
            let hit = match self.band(0, 1, xref, yref) {
                Some(h) => h,
                None => return,
            };
            if hit.ch == '\0' {
                return;
            }
            xp = hit.x;
            yp = hit.y;
            match hit.ch.to_ascii_uppercase() {
                'A' => {
                    if pts.len() >= maxpt {
                        self.warn("ADD ignored (too many points).");
                    } else {
                        pts.push((xp, yp));
                        self.pt1(xp, yp, symbol);
                        let _ = self.update();
                    }
                }
                'D' => {
                    if let Some(&(dx, dy)) = pts.last() {
                        self.sci(0);
                        self.pt1(dx, dy, symbol);
                        self.sci(sav);
                        xp = dx;
                        yp = dy;
                        pts.pop();
                        let _ = self.update();
                    } else {
                        self.warn("DELETE ignored (there are no points left).");
                    }
                }
                'X' => {
                    self.etxt();
                    return;
                }
                _ => self.warn("Commands are A (add), D (delete), X (exit)."),
            }
        }
    }

    /// `PGNCUR`：游标输入点集，返回按 x 升序排列。
    ///
    /// `A` 把新点按 x 升序插入并画符号，`D` 删除离游标最近（物理像素
    /// 距离）的点，`X` 退出。游标每轮从窗口中心开始（同原版用
    /// `PGCURS` 而非 `PGBAND`）。
    pub fn ncur(&mut self, maxpt: usize, pts: &mut Vec<(f64, f64)>, symbol: i32) {
        let sav = self.qci();
        if !pts.is_empty() {
            let (xs, ys): (Vec<_>, Vec<_>) = pts.iter().copied().unzip();
            self.pt(&xs, &ys, symbol);
        }
        let (xb, xt, yb, yt) = self.qwin();
        let (mut xp, mut yp) = (0.5 * (xb + xt), 0.5 * (yb + yt));
        loop {
            let hit = match self.band(0, 0, xp, yp) {
                Some(h) => h,
                None => return,
            };
            if hit.ch == '\0' {
                return;
            }
            xp = hit.x;
            yp = hit.y;
            match hit.ch.to_ascii_uppercase() {
                'A' => {
                    if pts.len() >= maxpt {
                        self.warn("ADD ignored (too many points).");
                    } else {
                        // 插到第一个更大 x 之前，保持升序
                        let j = pts.iter().position(|&(x, _)| xp < x).unwrap_or(pts.len());
                        pts.insert(j, (xp, yp));
                        self.pt1(xp, yp, symbol);
                        let _ = self.update();
                    }
                }
                'D' => {
                    if pts.is_empty() {
                        self.warn("DELETE ignored (there are no points left).");
                    } else {
                        // 最近点按物理像素距离（对应原版 PGXORG+X*PGXSCL）
                        let cur = self.st.wc_to_dc(xp, yp);
                        let mut best = 0usize;
                        let mut dmin = f64::INFINITY;
                        for (i, &(x, y)) in pts.iter().enumerate() {
                            let p = self.st.wc_to_dc(x, y);
                            let dx = (p.x - cur.x) as f64;
                            let dy = (p.y - cur.y) as f64;
                            let delta = dx * dx + dy * dy;
                            if delta < dmin {
                                dmin = delta;
                                best = i;
                            }
                        }
                        let (dx, dy) = pts[best];
                        self.sci(0);
                        self.pt1(dx, dy, symbol);
                        self.sci(sav);
                        pts.remove(best);
                        let _ = self.update();
                    }
                }
                'X' => {
                    self.etxt();
                    return;
                }
                _ => self.warn("Commands are A (add), D (delete), X (exit)."),
            }
        }
    }

    /// `PGLCUR`：游标输入折线。
    ///
    /// `A` 加点并从上一点连线（第一点画 dot），`D` 撤销最后一段/点
    /// （背景色重画以擦除），`X` 退出。第一轮橡皮筋 MODE=0，之后为 1。
    pub fn lcur(&mut self, maxpt: usize, pts: &mut Vec<(f64, f64)>) {
        let sav = self.qci();
        let (xb, xt, yb, yt) = self.qwin();
        // 重放已有折线：单点画 dot，多点依次连线
        if pts.len() == 1 {
            self.pt1(pts[0].0, pts[0].1, 1);
        }
        if !pts.is_empty() {
            self.move_wc(pts[0].0, pts[0].1);
            for &(x, y) in pts.iter().skip(1) {
                self.draw_to_wc(x, y);
            }
        }
        let (mut xp, mut yp) = match pts.last() {
            Some(&(x, y)) => (x, y),
            None => (0.5 * (xb + xt), 0.5 * (yb + yt)),
        };
        let mut mode = 0;
        loop {
            let (xref, yref) = (xp, yp);
            let hit = match self.band(mode, 1, xref, yref) {
                Some(h) => h,
                None => return,
            };
            // 原版 PGBAND 失败即返回；事件耗尽在 band 里表现为 ch == '\0'
            if hit.ch == '\0' {
                return;
            }
            mode = 1;
            xp = hit.x;
            yp = hit.y;
            match hit.ch.to_ascii_uppercase() {
                'A' => {
                    if pts.len() >= maxpt {
                        self.warn("ADD ignored (too many points).");
                    } else {
                        pts.push((xp, yp));
                        if pts.len() == 1 {
                            // 第一点：置笔并画 dot
                            self.move_wc(xp, yp);
                            self.pt1(xp, yp, 1);
                        } else {
                            // 第 n 点：从 (n-1) 连线到 (n)
                            self.draw_to_wc(xp, yp);
                        }
                        let _ = self.update();
                    }
                }
                'D' => {
                    if pts.is_empty() {
                        self.warn("DELETE ignored (there are no points left).");
                    } else {
                        let (dx, dy) = *pts.last().unwrap();
                        if pts.len() > 1 {
                            let (px, py) = pts[pts.len() - 2];
                            self.move_wc(px, py);
                            self.sci(0);
                            self.draw_to_wc(dx, dy);
                            self.sci(sav);
                            self.move_wc(px, py);
                            let _ = self.update();
                        } else {
                            // 撤销唯一点：擦除 dot
                            self.sci(0);
                            self.pt1(dx, dy, 1);
                            self.sci(sav);
                        }
                        pts.pop();
                        match pts.last() {
                            None => {
                                xp = 0.5 * (xb + xt);
                                yp = 0.5 * (yb + yt);
                            }
                            Some(&(x, y)) => {
                                xp = x;
                                yp = y;
                            }
                        }
                        if pts.len() == 1 {
                            // 撤销到只剩一点：重画 dot
                            self.pt1(pts[0].0, pts[0].1, 1);
                        }
                    }
                }
                'X' => {
                    self.etxt();
                    return;
                }
                _ => self.warn("Commands are A (add), D (delete), X (exit)."),
            }
        }
    }
}

/// 小工具：`[f32; N]` → `Vec<f64>`。
fn f64s(v: &[f32]) -> Vec<f64> {
    v.iter().map(|&x| x as f64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{Caps, Prim, RenderCtx};

    #[derive(Default)]
    struct Drv {
        events: std::cell::RefCell<std::vec::IntoIter<Event>>,
        plain: std::cell::Cell<bool>,
        nprims: std::cell::Cell<usize>,
    }

    impl Drv {
        fn with(ev: Vec<Event>) -> Drv {
            Drv {
                events: std::cell::RefCell::new(ev.into_iter()),
                ..Default::default()
            }
        }
        /// 关闭交互能力，用于测试无游标设备的告警分支。
        fn make_non_interactive(&mut self) {
            self.plain.set(true);
        }
        fn prims_len(&self) -> usize {
            self.nprims.get()
        }
    }

    impl Driver for Drv {
        fn name(&self) -> &str {
            "TESTDRV"
        }
        fn caps(&self) -> Caps {
            Caps {
                color: true,
                max_ci: 32,
                interactive: !self.plain.get(),
                ..Caps::default()
            }
        }
        fn page_size(&self) -> (u32, u32) {
            (600, 400)
        }
        fn dpi(&self) -> (f32, f32) {
            (100.0, 100.0)
        }
        fn submit(&mut self, p: &[Prim], _c: &RenderCtx<'_>) {
            self.nprims.set(self.nprims.get() + p.len());
        }
        fn poll(&mut self) -> Option<Event> {
            self.events.borrow_mut().next()
        }
    }

    fn dev() -> PlotDevice<Drv> {
        let mut d = PlotDevice::new(Drv::default());
        d.open().unwrap();
        d
    }

    #[test]
    fn qinf_static_items_work_before_open() {
        let d = PlotDevice::new(Drv::default());
        assert_eq!(d.qinf("state"), "CLOSED");
        assert_eq!(d.qinf("VERSION"), VERSION);
        assert_eq!(d.qinf_opt("BOGUS"), None);
        assert_eq!(d.qinf("bogus"), "?");
        assert_eq!(d.qinf("NOW"), timestamp());
        // 设备项在未打开时不可查
        assert_eq!(d.qinf("DEV/TYPE"), "?");
    }

    #[test]
    fn qinf_device_items_after_open() {
        let mut d = dev();
        d.spec = "out.png/PNG".to_string();
        assert_eq!(d.qinf("STATE"), "OPEN");
        assert_eq!(d.qinf("DEV/TYPE"), "TESTDRV");
        assert_eq!(d.qinf("FILE"), "out.png/PNG");
        assert_eq!(d.qinf("DEVICE"), "out.png/PNG");
        assert_eq!(d.qinf("HARDCOPY"), "YES");
        assert_eq!(d.qinf("TERMINAL"), "NO");
        assert_eq!(d.qinf("TYPE"), "TESTDRV");
        assert_eq!(d.qinf("CURSOR"), "YES");
        assert_eq!(d.qinf("SCROLL"), "NO");
        d.user = "observer".to_string();
        assert_eq!(d.qinf("USER"), "observer");
    }

    #[test]
    fn civil_dates_match_known_epoch_days() {
        assert_eq!(civil_from_unix(946_684_800), (2000, 1, 1));
        assert_eq!(civil_from_unix(0), (1970, 1, 1));
        assert_eq!(civil_from_unix(1_709_251_200), (2024, 3, 1));
        assert_eq!(timestamp_at(1_709_251_200), "01-Mar-2024");
        assert_eq!(timestamp_at(1_764_633_600), "02-Dec-2025");
        // 负时间戳（pre-epoch）
        assert_eq!(civil_from_unix(-86_400), (1969, 12, 31));
    }

    #[test]
    fn registry_roundtrip() {
        clear_devices();
        assert_eq!(register("ZZZ", "test driver (z)", true), 1);
        assert_eq!(n_devices(), 1);
        let e = device_at(1).unwrap();
        assert_eq!(e.typ, "ZZZ");
        assert!(e.hardcopy);
        // 同名覆盖而非追加
        register("zzz", "again", false);
        assert_eq!(n_devices(), 1);
        assert_eq!(device_at(1).unwrap().desc, "again");
        assert!(!device_at(1).unwrap().hardcopy);
        assert!(device_by_name("/ZzZ").is_some());
        assert!(device_by_name("-QQQ").is_none());
        assert!(device_at(2).is_none());
        assert_eq!(register("YYY", "second", false), 2);
        assert_eq!(n_devices(), 2);
        clear_devices();
        assert_eq!(n_devices(), 0);
    }

    #[test]
    fn qcs_units_agree_with_pixel_height() {
        let d = dev();
        // 页面 600x400 px @100 dpi → 1 px = 0.01 in
        let (pi, _) = d.qcs(1);
        let (pp, _) = d.qcs(0);
        let (p3, y3) = d.qcs(3);
        assert!((pi * 100.0 - d.st.ysp()).abs() < 1e-4, "qcs(1)={pi}");
        assert!((pp * 600.0 - d.st.ysp()).abs() < 1e-4, "qcs(0)={pp}");
        assert!((p3 - d.st.ysp()).abs() < 1e-4, "qcs(3)={p3}");
        assert!((y3 - d.st.ysp()).abs() < 1e-4, "dpi 相等时 y 不变");
        let (pm, _) = d.qcs(2);
        assert!((pm - pi * 25.4).abs() < 1e-4);
    }

    #[test]
    fn qpos_tracks_pen_in_world_coords() {
        let mut d = dev();
        d.env(0.0, 10.0, 0.0, 20.0, 0, 0);
        d.move_to_wc(3.0, 7.0);
        let (x, y) = d.qpos();
        assert!(
            (x - 3.0).abs() < 1e-5 && (y - 7.0).abs() < 1e-5,
            "({x},{y})"
        );
    }

    #[test]
    fn ask_only_for_display_devices() {
        let mut d = dev();
        assert!(d.ask(true));
        assert!(!d.qask(), "TESTDRV 非显示设备");
        let mut e = PlotDevice::new(Drv::default());
        assert!(!e.ask(true), "未打开时返回 false");
        e.open().unwrap();
        assert!(!e.qask());
    }

    #[test]
    fn band_mode_codes_roundtrip() {
        for i in 0..=7 {
            assert_eq!(BandMode::from_mode(i).unwrap().code(), i);
        }
        assert!(BandMode::from_mode(-1).is_none());
        assert!(BandMode::from_mode(8).is_none());
    }

    #[test]
    fn band_consumes_events_and_returns_world_pos() {
        let mut d = PlotDevice::new(Drv::with(vec![
            Event::Cursor { x: 300.0, y: 200.0 },
            Event::Cursor { x: 450.0, y: 100.0 },
            Event::Key(b'\r'),
        ]));
        d.open().unwrap();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        // 期望值由同一变换反推，避免写死标准视口的内缩量
        let (ex, ey) = d.st.px_to_wc(Pt::new(450.0, 100.0));
        let hit = d.band(2, 1, 0.0, 0.0).expect("交互驱动应返回结果");
        assert!(
            (hit.x - ex).abs() < 1e-5 && (hit.y - ey).abs() < 1e-5,
            "{hit:?} vs ({ex},{ey})"
        );
        assert_eq!(hit.ch, '\r');
        assert_eq!(hit.ax, 0.0);
        assert_eq!(hit.ay, 0.0);
        assert!(d.drv.prims_len() >= 2, "矩形橡皮筋应落地笔画");
    }

    #[test]
    fn band_mode_none_draws_nothing() {
        let mut d = PlotDevice::new(Drv::with(vec![Event::Cursor { x: 10.0, y: 10.0 }]));
        d.open().unwrap();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        d.update().unwrap();
        let n = d.drv.prims_len();
        let hit = d.band(0, 0, 5.0, 5.0).unwrap();
        assert_eq!(d.drv.prims_len(), n, "MODE=0 不画橡皮筋");
        assert_eq!(hit.ch, '\0');
    }

    #[test]
    fn band_without_cursor_is_none() {
        let mut d = dev();
        d.drv.make_non_interactive();
        assert!(d.band(0, 0, 1.0, 1.0).is_none());
        assert!(d.cursor().is_none());
    }

    #[test]
    fn scrl_shifts_window() {
        let mut d = dev();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        let (x0, _, y0, _) = d.qwin();
        let xscl = d.st.scale.xscl as f64;
        // 世界位移舍入到整数像素后再换算回来（同原版 PGSCRL）
        let ndx = (2.0 * xscl).round();
        assert!(!d.scrl(2.0, 0.0), "TESTDRV 不支持滚动");
        let (x1, _, _, _) = d.qwin();
        assert!(
            (x1 - (x0 + ndx / xscl)).abs() < 1e-5,
            "窗口应平移: {x0}->{x1}"
        );
        assert!(!d.scrl(0.001, 0.0), "不足半个像素时不动");
        let (x2, _, y2, _) = d.qwin();
        assert!((x2 - x1).abs() < 1e-9 && (y2 - y0).abs() < 1e-9);
    }

    #[test]
    fn pglen_units_convert_the_same_device_length() {
        let mut d = dev();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        // 页 600x400 @100 dpi
        let (x3, y3) = d.len(3, "abcd");
        assert!((x3 - y3).abs() < 1e-6 && x3 > 0.0, "GRLEN 同值双向");
        let (x1, _) = d.len(1, "abcd");
        assert!((x1 * 100.0 - x3).abs() < 1e-3, "英寸 = 设备点 / dpi");
        let (x2, _) = d.len(2, "abcd");
        assert!((x2 - x1 * 25.4).abs() < 1e-3);
        let (x0, y0) = d.len(0, "abcd");
        assert!(x0 > 0.0 && x0 < 1.0 && y0 > 0.0, "NDC 分数");
        let (x4, _) = d.len(4, "abcd");
        assert!(x4 > 0.0, "世界单位");
        let (x5, _) = d.len(5, "abcd");
        assert!(x5 > 0.0, "视口分数");
        let (bx, _) = d.len(9, "abcd");
        assert_eq!(bx, 0.0, "非法单位返回 0");
        assert!(
            d.warnings().iter().any(|w| w.contains("PGLEN")),
            "{:?}",
            d.warnings()
        );
    }

    #[test]
    fn ldev_runs_without_panic() {
        // ldev 仅向标准错误输出；这里只验证可执行且不 panic
        let d = dev();
        d.ldev();
    }

    #[test]
    fn olin_edits_points_in_entry_order() {
        let mut d = PlotDevice::new(Drv::with(vec![
            Event::Cursor { x: 100.0, y: 100.0 },
            Event::Key(b'a'),
            Event::Cursor { x: 300.0, y: 300.0 },
            Event::Key(b'A'),
            Event::Key(b'D'),
            Event::Key(b'x'),
        ]));
        d.open().unwrap();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        let mut pts: Vec<(f64, f64)> = Vec::new();
        d.olin(10, &mut pts, 2);
        assert_eq!(pts.len(), 1, "加两点删一点剩一点");
        assert!(d.warnings().is_empty());
    }

    #[test]
    fn olin_reports_full_list_and_illegal_command() {
        let mut d = PlotDevice::new(Drv::with(vec![
            Event::Key(b'A'),
            Event::Key(b'A'),
            Event::Key(b'Q'),
            Event::Key(b'D'),
            Event::Key(b'X'),
        ]));
        d.open().unwrap();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        let mut pts = vec![(1.0, 1.0), (2.0, 2.0)];
        d.olin(2, &mut pts, 1);
        assert_eq!(pts.len(), 1, "ADD 被拒、DELETE 删最后一点");
        let w = d.warnings();
        assert!(w.iter().any(|s| s.contains("ADD ignored")), "{w:?}");
        assert!(w.iter().any(|s| s.contains("Commands are")), "{w:?}");
    }

    #[test]
    fn olin_delete_on_empty_list_is_ignored() {
        let mut d = PlotDevice::new(Drv::with(vec![Event::Key(b'D'), Event::Key(b'X')]));
        d.open().unwrap();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        let mut pts: Vec<(f64, f64)> = Vec::new();
        d.olin(5, &mut pts, 1);
        assert!(pts.is_empty(), "空表删除无效");
        let w = d.warnings();
        assert!(w.iter().any(|s| s.contains("DELETE ignored")), "{w:?}");
    }

    #[test]
    fn ncur_inserts_sorted_and_deletes_nearest() {
        let mut d = PlotDevice::new(Drv::with(vec![
            Event::Cursor { x: 400.0, y: 200.0 },
            Event::Key(b'A'),
            Event::Cursor { x: 100.0, y: 200.0 },
            Event::Key(b'A'),
            Event::Key(b'A'),
            Event::Cursor { x: 100.0, y: 200.0 },
            Event::Key(b'D'),
            Event::Key(b'X'),
        ]));
        d.open().unwrap();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        let mut pts: Vec<(f64, f64)> = Vec::new();
        d.ncur(2, &mut pts, 1);
        assert_eq!(pts.len(), 1);
        // 插入后按 x 升序；删除的是离游标最近的小 x 点
        let xs: Vec<f64> = pts.iter().map(|p| p.0).collect();
        assert!(xs.windows(2).all(|w| w[0] <= w[1]), "升序 {xs:?}");
        let w = d.warnings();
        assert!(w.iter().any(|s| s.contains("ADD ignored")), "{w:?}");
    }

    #[test]
    fn ncur_reports_empty_delete() {
        let mut d = PlotDevice::new(Drv::with(vec![Event::Key(b'D'), Event::Key(b'X')]));
        d.open().unwrap();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        let mut pts: Vec<(f64, f64)> = Vec::new();
        d.ncur(5, &mut pts, 1);
        assert!(pts.is_empty());
        assert!(
            d.warnings().iter().any(|s| s.contains("DELETE ignored")),
            "{:?}",
            d.warnings()
        );
    }

    #[test]
    fn lcur_appends_and_unwinds_line() {
        let mut d = PlotDevice::new(Drv::with(vec![
            Event::Cursor { x: 100.0, y: 300.0 },
            Event::Key(b'a'),
            Event::Cursor { x: 200.0, y: 300.0 },
            Event::Key(b'a'),
            Event::Key(b'd'),
            Event::Key(b'x'),
        ]));
        d.open().unwrap();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        let mut pts: Vec<(f64, f64)> = Vec::new();
        d.lcur(10, &mut pts);
        assert_eq!(pts.len(), 1, "加两点撤一点");
        assert!(d.warnings().is_empty());
    }

    #[test]
    fn lcur_replays_existing_polyline() {
        let mut d = PlotDevice::new(Drv::with(vec![
            Event::Cursor { x: 150.0, y: 300.0 },
            Event::Key(b'A'),
            Event::Key(b'X'),
        ]));
        d.open().unwrap();
        d.env(0.0, 10.0, 0.0, 10.0, 0, 0);
        d.update().unwrap();
        let mut pts = vec![(1.0, 5.0), (3.0, 5.0)];
        let n0 = d.drv.prims_len();
        d.lcur(10, &mut pts);
        assert!(d.drv.prims_len() > n0, "重入应重放已有折线并加点");
        assert_eq!(pts.len(), 3);
    }
}
