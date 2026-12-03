//! `PGTBOX`：带 (DD) HH MM SS.S 时间标签的坐标框。
//!
//! 对应原版 `pgtbox.f` 及其 7 个辅助子程序（PGTBX1..7）与 `pgnpl.f`，
//! 算法逐行照抄，保证刻度选择与标签格式和原版一致：
//! - [`PlotDevice::tbox`] = `PGTBOX` 主流程（先按 `PGBOX` 画框与刻度，
//!   仅当选项含 `Z` 时启用时间标签，且 `N`/`M` 才写标签）；
//! - [`Self::tbx1`]：决定刻度间隔与标签最细单位（秒/分/时/日）；
//! - [`Self::tbx3`]：标签重叠 / 刻度过密时改用更大的候选刻度；
//! - [`Self::tbx4`]：主标签引擎（沿轴两遍书写，只写变化的字段）；
//! - [`tbx5`]/[`tbx6`]/[`tbx7`]：秒值换算、字段取舍、标签拼装。
//!
//! 时间标签哲学：最左（下）刻度带完整标签，其后只写变化的字段；
//! 负字段带 `-` 号，正字段不带。跨越零点时零刻度带完整标签。

use crate::device::PlotDevice;
use crate::driver::Driver;

/// PGTBX1 秒级刻度候选表（单位秒）。
const TICKS1: [f64; 19] = [
    0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 10.0, 15.0,
    20.0, 30.0,
];
const NSUBS1: [i32; 19] = [4, 4, 2, 4, 4, 2, 4, 4, 2, 4, 4, 3, 4, 5, 3, 2, 3, 2, 3];
/// PGTBX1 分钟级刻度候选表（单位分）。
const TICKS2: [f64; 10] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 10.0, 15.0, 20.0, 30.0];
const NSUBS2: [i32; 10] = [4, 4, 3, 4, 5, 3, 2, 3, 2, 3];
/// PGTBX1 小时级（含 day 字段）刻度候选表（单位时）。
const TICKS3: [f64; 6] = [1.0, 2.0, 3.0, 4.0, 6.0, 12.0];
const NSUBS3: [i32; 6] = [4, 4, 3, 4, 3, 2];
/// PGTBX1 小时（无 day）或天级刻度候选表（单位 TSCALE）。
const TICKS4: [f64; 8] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 9.0];
const NSUBS4: [i32; 8] = [4, 4, 3, 4, 5, 3, 4, 3];

/// PGTBX7 字段上标串：`SUP[字段][上标类型]`。
///
/// 字段 0=DD 1=HH 2=MM 3=SS；类型 0=DHMS（d h m s）、1=DMS（° ' "）、
/// 2=无上标占位（`\u \d` 上标一个空格，最后一个字段会被删去）。
const SUP: [[&str; 3]; 4] = [
    ["\\ud\\d", "\\u\\(2199)\\d", "\\u \\d"],
    ["\\uh\\d", "\\u\\(2729)\\d", "\\u \\d"],
    ["\\um\\d", "\\u\\(2727)\\d", "\\u \\d"],
    ["\\us\\d", "\\u\\(2728)\\d", "\\u \\d"],
];
/// 对应上标串长度（原版 `TRLEN`）。
const TRLEN: [usize; 3] = [5, 11, 5];

/// 上标类型（原版 `SUPTYP`）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum SupTyp {
    /// 无上标
    None,
    /// `H` 选项：d h m s 上标
    Dhms,
    /// `D` 选项：° ' " 上标
    Dms,
}

/// `PGNPL`：整数位数（负号计 1 位），对应 `pgnpl.f`（`NMAX` 告警分支
/// 仅在格式字段可能溢出时触发，本模块调用时 `NMAX <= 0`，略去）。
fn npl(n: i64) -> i32 {
    let mut p = if n == 0 {
        1
    } else {
        (n.abs() as f64).log10() as i32 + 1
    };
    if n < 0 {
        p += 1;
    }
    p
}

/// PGTBX2：从候选表选最近刻度。返回 `(刻度, 建议子分划, 选中下标)`；
/// 仅当输入 `NSUB == 0`（`nsub_given`）时给出建议子分划。
fn tbx2(tock: f64, ticks: &[f64], nsubs: &[i32], nsub_given: bool) -> (f64, i32, usize) {
    let mut dmin = f64::INFINITY;
    let (mut tick, mut itick, mut nsub) = (0.0f64, 0usize, 0i32);
    for (i, (&t, &ns)) in ticks.iter().zip(nsubs.iter()).enumerate() {
        let diff = (tock - t).abs();
        if diff < dmin {
            tick = t;
            if nsub_given {
                nsub = ns;
            }
            itick = i;
            dmin = diff;
        }
    }
    (tick, nsub, itick)
}

/// PGTBX5：秒 → (符号, DD, HH, MM, SS.S)。
fn tbx5(doday: bool, tsec: f64) -> (char, i32, i32, i32, f64) {
    let asign = if tsec < 0.0 { '-' } else { ' ' };
    let a = tsec.abs();
    let s = a % 60.0;
    let it = (a - s).round() as i32 / 60; // NINT(ABS(TSEC)-S) / 60
    let m = it % 60;
    let it = (it - m) / 60;
    let (h, d) = if doday {
        (it % 24, (it - it % 24) / 24)
    } else {
        (it, 0)
    };
    (asign, d, h, m, s)
}

/// PGTBX6：按 `TSCALE` 决定要写的字段并做进位修正。
///
/// 返回 `(DD HH MM, SS.S, 是否写 DD/HH/MM/SS)`。
fn tbx6(
    doday: bool,
    mod24: bool,
    tscale: i32,
    dd: i32,
    hh: i32,
    mm: i32,
    ss: f64,
) -> ([i32; 3], f64, [bool; 4]) {
    let mut ival = [dd, hh, mm];
    let mut rval = ss;
    if tscale > 1 {
        // 秒字段被舍去时，把 59.999 之类的舍入进位补到分/时/日
        let wm = (ss / 60.0).round() as i32;
        ival[2] += wm;
        if ival[2] == 60 {
            ival[2] = 0;
            ival[1] += 1;
            if doday && ival[1] == 24 {
                ival[1] = 0;
                ival[0] += 1;
            }
        }
    }
    if mod24 {
        ival[1] %= 24;
    }
    let writ: [bool; 4] = match tscale {
        1 => [doday, true, true, true],
        60 => {
            rval = 0.0;
            [doday, true, true, false]
        }
        3600 => {
            ival[2] = 0;
            [doday, true, false, false]
        }
        _ => {
            // 86400：只写 day 字段
            ival[1] = 0;
            ival[2] = 0;
            rval = 0.0;
            [true, false, false, false]
        }
    };
    (ival, rval, writ)
}

/// PGTBX7：拼 (DD) HH MM SS.S 标签（含字段上标转义）。
///
/// 返回 `(标签, 最后写入字段的首偏移)`；后者供首标签测量
/// `TEXT(LAST:TLEN)` 使用。
#[allow(clippy::too_many_arguments)]
fn tbx7(
    suptyp: SupTyp,
    signf: char,
    asign: char,
    ival: &[i32; 3],
    rval: f64,
    writ: &[bool; 4],
    sprec: usize,
    do2: bool,
) -> (String, usize) {
    let sup = match suptyp {
        SupTyp::Dhms => 0,
        SupTyp::Dms => 1,
        SupTyp::None => 2,
    };
    let mut text = String::new();
    let mut last = 0usize;
    let push_field = |text: &mut String, last: &mut usize, piece: String| {
        *last = text.len();
        *text += &piece;
    };
    // DD 字段：I6 右对齐后去前导空格
    if writ[0] {
        let flen = npl(ival[0] as i64);
        let field = format!("{:>6}", ival[0]);
        let fs = 6 - flen as usize;
        let mut piece = String::new();
        if signf == 'D' && asign != ' ' {
            piece.push(asign);
        }
        piece.push_str(&field[fs..]);
        piece.push_str(SUP[0][sup]);
        push_field(&mut text, &mut last, piece);
    }
    // HH 字段：I6 + 可选前导零（DO2）
    if writ[1] {
        let flen = npl(ival[1] as i64);
        let mut field = format!("{:>6}", ival[1]);
        let mut fs = 6 - flen as usize;
        if do2 && flen == 1 {
            fs -= 1;
            field.replace_range(fs..fs + 1, "0");
        }
        let mut piece = String::new();
        if signf == 'H' && asign != ' ' {
            piece.push(asign);
        }
        piece.push_str(&field[fs..]);
        piece.push_str(SUP[1][sup]);
        push_field(&mut text, &mut last, piece);
    }
    // MM 字段：I2（可带前导零）+ 上标
    if writ[2] {
        let mut field = format!("{:2}", ival[2]);
        field.push_str(SUP[2][sup]);
        let fmax = 2 + TRLEN[sup];
        let mut fs = 0usize;
        if field.as_bytes()[0] == b' ' {
            if do2 {
                field.replace_range(0..1, "0");
            } else {
                fs = 1;
            }
        }
        let mut piece = String::new();
        if signf == 'M' && asign != ' ' {
            piece.push(asign);
        }
        piece.push_str(&field[fs..fmax]);
        push_field(&mut text, &mut last, piece);
    }
    // SS 字段：整数或最多 3 位小数（小数点正上方放上标）
    if writ[3] {
        let (mut field, fmax): (String, usize) = if sprec >= 1 {
            let ir1 = rval as i64;
            let ir2 = ((rval - ir1 as f64) * 10f64.powi(sprec as i32)).round() as i64;
            let mut f = format!("{:2}.\\b{}", ir1, SUP[3][sup]);
            f.push_str(&format!("{:>width$}", ir2, width = sprec));
            // I_w 右对齐的前导空格最多补两个 '0'
            let ip = 5 + TRLEN[sup];
            if f.as_bytes().get(ip) == Some(&b' ') {
                f.replace_range(ip..ip + 1, "0");
            }
            if f.as_bytes().get(ip + 1) == Some(&b' ') {
                f.replace_range(ip + 1..ip + 2, "0");
            }
            (f, 1 + 2 + sprec)
        } else {
            let mut f = format!("{:2}", rval.round() as i64);
            f.push_str(SUP[3][sup]);
            (f, 2 + TRLEN[sup])
        };
        let mut fs = 0usize;
        if field.as_bytes()[0] == b' ' {
            if do2 {
                field.replace_range(0..1, "0");
            } else {
                fs = 1;
            }
        }
        let mut piece = String::new();
        if signf == 'S' && asign != ' ' {
            piece.push(asign);
        }
        piece.push_str(&field[fs..fmax]);
        push_field(&mut text, &mut last, piece);
    }
    // 无上标模式的兜底：最后一个字段的 `\u \d` 占位不产生视觉效果
    if text.len() >= 5 && &text[text.len() - 5..] == "\\u \\d" {
        text.truncate(text.len() - 5);
    }
    (text, last)
}

impl<D: Driver> PlotDevice<D> {
    /// `PGTBOX`：画框与刻度，并可用 (DD) HH MM SS.S 风格标注时间轴。
    ///
    /// 选项为 `PGBOX` 选项外加上：`Z` 启用时间标签（窗口须为秒）、
    /// `Y` 省略 day 字段（时累计可超 24）、`X` 时字段对 24 取模、
    /// `H`/`D` 用 d h m s 或 ° ' " 上标、`F` 省略第一个标签、
    /// `O` 小于 10 的数不带前导零。`XTICK`/`YTICK` 为秒。
    #[allow(clippy::too_many_arguments)]
    pub fn tbox(&mut self, xopt: &str, xtick: f64, nxsub: i32, yopt: &str, ytick: f64, nysub: i32) {
        let mut xtickd = xtick;
        let mut ytickd = ytick;
        let mut nxsubd = nxsub;
        let mut nysubd = nysub;
        let (xmin, xmax, ymin, ymax) = self.qwin();

        // X 轴：时间标签预置（算 TSCALE 与缺省刻度）
        let xxopt = xopt.to_ascii_uppercase();
        let mut xtime = false;
        let mut dodayx = true;
        let mut tscalx = 1i32;
        if xxopt.contains('Z') {
            if (xmax - xmin).abs() < 0.001 {
                self.warn("PGTBOX: X-axis time interval too small (< 1 ms) for time labels");
            } else {
                xtime = true;
                if xxopt.contains('Y') || xxopt.contains('D') {
                    dodayx = false;
                }
                tscalx = self.tbx1('X', &mut dodayx, true, xmin, xmax, &mut xtickd, &mut nxsubd);
            }
        }
        // Y 轴同上；标签默认垂直（`V` 才平行）
        let yyopt = yopt.to_ascii_uppercase();
        let mut ytime = false;
        let mut dodayy = true;
        let mut tscaly = 1i32;
        if yyopt.contains('Z') {
            if (ymax - ymin).abs() < 0.001 {
                self.warn("PGTBOX: Y-axis time interval too small (< 1ms) for time labels");
            } else {
                ytime = true;
                if yyopt.contains('Y') || yyopt.contains('D') {
                    dodayy = false;
                }
                let dopara = !yyopt.contains('V');
                tscaly = self.tbx1(
                    'Y',
                    &mut dodayy,
                    dopara,
                    ymin,
                    ymax,
                    &mut ytickd,
                    &mut nysubd,
                );
            }
        }

        // 画框：时间标签时禁用 PGBOX 的对数（L）与数字标签（N/M）
        let mut bx = xxopt.clone();
        if xtime {
            disable_opt(&mut bx, 'L');
            disable_opt(&mut bx, 'N');
            disable_opt(&mut bx, 'M');
        }
        let mut by = yyopt.clone();
        if ytime {
            disable_opt(&mut by, 'L');
            disable_opt(&mut by, 'N');
            disable_opt(&mut by, 'M');
        }
        self.box_(&bx, xtickd, nxsubd, &by, ytickd, nysubd);

        // 时间标签（沿用用户原始选项）
        let xu = xopt.to_ascii_uppercase();
        if xtime && (xu.contains('N') || xu.contains('M')) {
            let first = !xu.contains('F');
            let suptyp = if xu.contains('D') {
                SupTyp::Dms
            } else if xu.contains('H') {
                SupTyp::Dhms
            } else {
                SupTyp::None
            };
            let mut do2 = true;
            if xu.contains('O') {
                do2 = false;
            }
            let mod24 = xu.contains('X');
            if xu.contains('N') {
                self.tbx4(
                    dodayx, suptyp, 'X', true, first, xmin, xmax, tscalx, xtickd, do2, true, mod24,
                );
            }
            if xu.contains('M') {
                self.tbx4(
                    dodayx, suptyp, 'X', false, first, xmin, xmax, tscalx, xtickd, do2, true, mod24,
                );
            }
        }
        let yu = yopt.to_ascii_uppercase();
        if ytime && (yu.contains('N') || yu.contains('M')) {
            let first = !yu.contains('F');
            let suptyp = if yu.contains('D') {
                SupTyp::Dms
            } else if yu.contains('H') {
                SupTyp::Dhms
            } else {
                SupTyp::None
            };
            let dopara = !yu.contains('V');
            let mut do2 = true;
            if dopara && yu.contains('O') {
                do2 = false;
            }
            let mod24 = yu.contains('X');
            if yu.contains('N') {
                self.tbx4(
                    dodayy, suptyp, 'Y', true, first, ymin, ymax, tscaly, ytickd, do2, dopara,
                    mod24,
                );
            }
            if yu.contains('M') {
                self.tbx4(
                    dodayy, suptyp, 'Y', false, first, ymin, ymax, tscaly, ytickd, do2, dopara,
                    mod24,
                );
            }
        }
    }

    /// PGTBX1：决定刻度间隔与标签最细单位，返回 `TSCALE`
    /// （1=秒、60=分、3600=时、86400=日）。
    #[allow(clippy::too_many_arguments)]
    fn tbx1(
        &mut self,
        axis: char,
        doday: &mut bool,
        dopara: bool,
        tmin: f64,
        tmax: f64,
        tick: &mut f64,
        nsub: &mut i32,
    ) -> i32 {
        // 两端都不足一天时 day 字段多余
        if tmin.abs() < 24.0 * 3600.0 && tmax.abs() < 24.0 * 3600.0 {
            *doday = false;
        }
        let tint = (tmax - tmin).abs();
        *tick = tick.abs();
        if *tick != 0.0 {
            if *tick >= tint {
                self.warn("PGTBX1: user given tick bigger than time interval; will auto-tick");
                *tick = 0.0;
            } else if *tick < 0.001 {
                self.warn("PGTBX1: user given tick too small (< 1 ms); will auto-tick");
                *tick = 0.0;
            } else {
                // 用户刻度直接决定标签单位
                let tscale = if *tick % 60.0 != 0.0 {
                    1
                } else if *tick % 3600.0 != 0.0 {
                    60
                } else if !*doday || *tick % (24.0 * 3600.0) != 0.0 {
                    // 原版两分支同值（非整天刻度按小时标）
                    3600
                } else {
                    24 * 3600
                };
                if *nsub == 0 {
                    *nsub = 2;
                }
                return tscale;
            }
        }
        // 自动刻度：按时间间隔选标签最细单位
        let tscale = if tint <= 5.0 * 60.0 {
            1
        } else if tint <= 5.0 * 3600.0 {
            60
        } else if !*doday || tint <= 5.0 * 24.0 * 3600.0 {
            // 原版两分支同值（不启用日字段或跨度 ≤ 5 天按时标）
            3600
        } else {
            3600 * 24
        };
        let tints = tint / tscale as f64;
        if tscale == 1 {
            // 秒：可能需要小数位；用典型标签估宽
            let (ntick, s): (f64, &str) = if dopara {
                if tints <= 0.01 {
                    (4.0, "60.423")
                } else if tints <= 0.1 {
                    (5.0, "60.42")
                } else if tints <= 1.0 {
                    (6.0, "60.4")
                } else {
                    (6.0, "60s")
                }
            } else {
                (6.0, " ")
            };
            let (t, nc, itick) = tbx2(tints / ntick, &TICKS1, &NSUBS1, *nsub == 0);
            *tick = t;
            if *nsub == 0 {
                *nsub = nc;
            }
            self.tbx3(
                *doday, 0, tscale, tints, &TICKS1, &NSUBS1, itick, axis, dopara, s, tick, nsub,
            );
        } else if tscale == 60 {
            let (t, nc, itick) = tbx2(tints / 6.0, &TICKS2, &NSUBS2, *nsub == 0);
            *tick = t;
            if *nsub == 0 {
                *nsub = nc;
            }
            let s = if dopara { "42m" } else { " " };
            self.tbx3(
                *doday, 0, tscale, tints, &TICKS2, &NSUBS2, itick, axis, dopara, s, tick, nsub,
            );
        } else if tscale == 3600 && *doday {
            let (t, nc, itick) = tbx2(tints / 6.0, &TICKS3, &NSUBS3, *nsub == 0);
            *tick = t;
            if *nsub == 0 {
                *nsub = nc;
            }
            let s = if dopara { "42h" } else { " " };
            self.tbx3(
                *doday, 0, tscale, tints, &TICKS3, &NSUBS3, itick, axis, dopara, s, tick, nsub,
            );
        } else {
            // 无 day 字段的小时或天数：数字大，减少主刻度防标签重叠
            let (ntick, s): (f64, String) = if dopara {
                let tmins = tmin.abs() / tscale as f64;
                let tmaxs = tmax.abs() / tscale as f64;
                let np = npl((tints.max(tmins).max(tmaxs)).round() as i64);
                let ntick = if np <= 3 {
                    6.0
                } else if np == 4 {
                    5.0
                } else {
                    4.0
                };
                // STR(NPL+1:) = 'd'
                let mut strv = String::from("345678912");
                strv.truncate(np as usize);
                strv.push('d');
                (ntick, strv)
            } else {
                (6.0, " ".to_string())
            };
            let tock = tints / ntick;
            let np1 = npl(tock.round() as i64);
            let (t, nc, itick) = tbx2(tock / 10f64.powi(np1 - 1), &TICKS4, &NSUBS4, *nsub == 0);
            *tick = t * 10f64.powi(np1 - 1);
            if *nsub == 0 {
                *nsub = nc;
            }
            self.tbx3(
                *doday, np1, tscale, tints, &TICKS4, &NSUBS4, itick, axis, dopara, &s, tick, nsub,
            );
        }
        *tick *= tscale as f64;
        tscale
    }

    /// PGTBX3：预估标签重叠或刻度过密时改用列表中更大的刻度。
    ///
    /// `np` 为天数分支的位数（`PGNPL`），其余分支传 0。
    #[allow(clippy::too_many_arguments)]
    fn tbx3(
        &mut self,
        doday: bool,
        np: i32,
        tscale: i32,
        tints: f64,
        ticks: &[f64],
        nsubs: &[i32],
        itick: usize,
        axis: char,
        dopara: bool,
        s: &str,
        tick: &mut f64,
        nsub: &mut i32,
    ) {
        // PGLEN(4)：典型标签长度（世界单位 = 秒）；平行 Y 或垂直 X 的
        // 标签取 y 方向长度
        let (lenx, leny) = self.len(4, s);
        let mut lens = lenx as f64;
        if (dopara && axis == 'Y') || (!dopara && axis == 'X') {
            lens = leny as f64;
        }
        const NTICMX: i32 = 8;
        let ntick = (tints / *tick) as i32;
        let crowded = (dopara && lens / tscale as f64 > 0.9 * *tick) || ntick > NTICMX;
        if tscale == 1 || tscale == 60 || (tscale == 3600 && doday) {
            if itick + 1 < ticks.len() && crowded && ticks[itick + 1] < tints {
                *nsub = nsubs[itick + 1];
                *tick = ticks[itick + 1];
            }
        } else if crowded {
            if itick + 1 < ticks.len() {
                if ticks[itick + 1] * 10f64.powi(np - 1) < tints {
                    *nsub = nsubs[itick + 1];
                    *tick = ticks[itick + 1] * 10f64.powi(np - 1);
                }
            } else if ticks[0] * 10f64.powi(np) < tints {
                *nsub = nsubs[0];
                *tick = ticks[0] * 10f64.powi(np);
            }
        }
    }

    /// PGTBX4：主标签引擎——沿轴收集刻度并两遍书写（远离零点）。
    #[allow(clippy::too_many_arguments)]
    fn tbx4(
        &mut self,
        doday: bool,
        suptyp: SupTyp,
        axis: char,
        convtl: bool,
        first: bool,
        tmin: f64,
        tmax: f64,
        tscale: i32,
        tick: f64,
        do2: bool,
        dopara: bool,
        mod24: bool,
    ) {
        const MAXTIK: usize = 1000;
        self.buffer_on();
        let sd = if tmax < tmin { -1i64 } else { 1 };
        let is = if tmin < 0.0 { -1i64 } else { 1 };
        // 首个刻度（对齐到 tick 的整数倍）
        let mut nt = (tmin / tick) as i64;
        if is * sd == 1 && tmin.abs() > (nt.abs() as f64) * tick {
            nt += sd;
        }
        let mut time = nt as f64 * tick;
        if (sd == 1 && (time < tmin || time > tmax)) || (sd == -1 && (time > tmin || time < tmax)) {
            self.buffer_off();
            return;
        }
        // 逐刻度换算字段与窗口内分数位置
        let mut asign: Vec<char> = Vec::new();
        let (mut dd, mut hh, mut mm, mut ss) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut tfrac: Vec<f64> = Vec::new();
        let mut izero: Option<usize> = None;
        loop {
            if (sd == 1 && time > tmax + 1.0e-5) || (sd == -1 && time < tmax - 1.0e-5) {
                break;
            }
            if asign.len() >= MAXTIK {
                // 原版消息把 "you have" 与 "asked" 拼在一起，照抄
                self.warn("PGTBX4: storage exhausted -- you haveasked for far too many ticks");
                break;
            }
            let (sg, d, h, m, s) = tbx5(doday, time);
            asign.push(sg);
            dd.push(d);
            hh.push(h);
            mm.push(m);
            ss.push(s);
            tfrac.push((time - tmin) / (tmax - tmin));
            if nt == 0 {
                izero = Some(asign.len() - 1);
            }
            nt += sd;
            time = nt as f64 * tick;
        }
        let it = asign.len();
        if it == 0 {
            self.buffer_off();
            return;
        }
        // 小数字段精度
        let sprec = if tscale == 1 {
            if tick < 0.01 {
                3
            } else if tick < 0.1 {
                2
            } else if tick < 1.0 {
                1
            } else {
                0
            }
        } else {
            0
        };
        let signf = if doday { 'D' } else { 'H' };
        // 首刻度标签（完整字段）
        let (ival_f, rval_f, writ_f) = tbx6(doday, mod24, tscale, dd[0], hh[0], mm[0], ss[0]);
        let (text_f, last_f) = tbx7(
            suptyp, signf, asign[0], &ival_f, rval_f, &writ_f, sprec, do2,
        );
        // 标签位置：常规边或非常规边，位移以字符高计
        let (axloc, disp): (&str, f64) = if axis == 'X' {
            if convtl {
                ("B", if suptyp != SupTyp::None { 1.4 } else { 1.2 })
            } else {
                ("T", 0.7)
            }
        } else if convtl {
            if dopara {
                ("L", 0.7)
            } else {
                ("LV", 0.7)
            }
        } else if dopara {
            ("R", if suptyp != SupTyp::None { 1.7 } else { 1.9 })
        } else {
            // 垂直右轴：右对齐，位移按首标签宽 / 字符高
            let probe = if asign[0] != '-' && tmin * tmax < 0.0 {
                format!(" -{text_f}")
            } else {
                format!(" {text_f}")
            };
            let (xlen, _) = self.len(2, &probe);
            let (xlen2, _) = self.qcs(2);
            ("RV", (xlen / xlen2) as f64)
        };
        // 首标签：末字段对准刻度
        if first {
            let (xlen, ylen) = self.len(5, &text_f[last_f..]);
            let (coord, just) = if axis == 'X' {
                (tfrac[0] + xlen as f64 / 2.0, 1.0)
            } else if dopara {
                (tfrac[0] + ylen as f64 / 2.0, 1.0)
            } else {
                (tfrac[0], 1.0)
            };
            self.mtxt(axloc, disp as f32, coord as f32, just, &text_f);
        }
        if it == 1 {
            self.buffer_off();
            return;
        }
        let fjust_rest = if axis == 'X' || dopara { 0.5 } else { 1.0 };
        // 零点邻近刻度
        let mut ipos: Option<usize> = None;
        let mut ineg: Option<usize> = None;
        if let Some(iz) = izero {
            if iz >= 1 {
                let j = iz - 1;
                if asign[j] == '-' {
                    ineg = Some(j);
                } else if asign[j] == ' ' {
                    ipos = Some(j);
                }
            }
            if iz + 1 < it {
                let j = iz + 1;
                if asign[j] == '-' {
                    ineg = Some(j);
                } else if asign[j] == ' ' {
                    ipos = Some(j);
                }
            }
        }
        // 零刻度标签（符号翻转）；字段值无条件算一次以修正原版
        // IZERO==1 时 IVALZ 未初始化的问题
        let ivalz = izero.map(|iz| tbx6(doday, mod24, tscale, dd[iz], hh[iz], mm[iz], ss[iz]));
        if let (Some(iz), Some((ival_z, rval_z, writ_z))) = (izero, ivalz) {
            if iz != 0 {
                if asign[iz - 1] == ' ' {
                    asign[iz] = '-';
                }
                let (tz, _last) = tbx7(
                    suptyp, signf, asign[iz], &ival_z, rval_z, &writ_z, sprec, do2,
                );
                self.mtxt(axloc, disp as f32, tfrac[iz] as f32, fjust_rest, &tz);
            }
        }
        // 无零点且方向穿越零时补一个虚拟刻度（用于「不变字段」判断）
        let ival_l = if izero.is_none() && sd * is == -1 {
            if (sd == -1 && time <= 0.0) || (sd == 1 && time >= 0.0) {
                time = 0.0;
            }
            let (_sg, d, h, m, s) = tbx5(doday, time);
            Some(tbx6(doday, mod24, tscale, d, h, m, s))
        } else {
            None
        };
        // 书写遍数与起止（1-based → 0-based）
        let passes: Vec<(isize, isize)> = match izero {
            None => {
                if is * sd == 1 {
                    vec![(0, it as isize - 1)]
                } else {
                    vec![(it as isize - 1, 0)]
                }
            }
            Some(izf) => {
                let iz = izf as isize;
                if ineg.is_none() || ipos.is_none() {
                    if iz == it as isize - 1 {
                        vec![(iz, 0)]
                    } else {
                        vec![(iz, it as isize - 1)]
                    }
                } else {
                    vec![(iz, 0), (iz, it as isize - 1)]
                }
            }
        };
        for &(jst, jend) in &passes {
            // 前一刻度字段：零刻度 / 虚拟刻度 / 首刻度
            let mut ivalo: [i32; 3] = if let Some((iv, _, _)) = ivalz {
                iv
            } else if jst == 0 {
                ival_f
            } else {
                ival_l.as_ref().expect("虚拟刻度已生成").0
            };
            let inc = if jend < jst { -1isize } else { 1 };
            let mut j = jst;
            loop {
                if j != 0 && Some(j as usize) != izero {
                    let (ival, rval, mut writ) = tbx6(
                        doday,
                        mod24,
                        tscale,
                        dd[j as usize],
                        hh[j as usize],
                        mm[j as usize],
                        ss[j as usize],
                    );
                    // 只写变化的字段
                    for k in 0..3 {
                        if ival[k] == ivalo[k] {
                            writ[k] = false;
                        }
                    }
                    let (t, _last) = tbx7(
                        suptyp,
                        signf,
                        asign[j as usize],
                        &ival,
                        rval,
                        &writ,
                        sprec,
                        do2,
                    );
                    self.mtxt(axloc, disp as f32, tfrac[j as usize] as f32, fjust_rest, &t);
                    ivalo = ival;
                }
                if j == jend {
                    break;
                }
                j += inc;
            }
        }
        self.buffer_off();
    }
}

/// 原版用「替换为空格」禁用选项串里的首处字符（而非删除）。
fn disable_opt(s: &mut String, c: char) {
    if let Some(p) = s.find(c) {
        s.replace_range(p..p + 1, " ");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{Caps, Driver, Prim, RenderCtx};
    use crate::PlotDevice;

    #[derive(Default)]
    struct Drv {
        nprims: std::cell::Cell<usize>,
    }

    impl Driver for Drv {
        fn name(&self) -> &str {
            "TESTDRV"
        }
        fn caps(&self) -> Caps {
            Caps {
                color: true,
                max_ci: 32,
                ..Caps::default()
            }
        }
        fn page_size(&self) -> (u32, u32) {
            (800, 600)
        }
        fn dpi(&self) -> (f32, f32) {
            (100.0, 100.0)
        }
        fn submit(&mut self, p: &[Prim], _c: &RenderCtx<'_>) {
            self.nprims.set(self.nprims.get() + p.len());
        }
        fn checksum(&self) -> u64 {
            self.nprims.get() as u64
        }
    }

    impl Drv {
        fn prims_len(&self) -> usize {
            self.nprims.get()
        }
    }

    fn dev() -> PlotDevice<Drv> {
        let mut d = PlotDevice::new(Drv::default());
        d.open().unwrap();
        d
    }

    #[test]
    fn pgnpl_counts_digits_and_sign() {
        assert_eq!(npl(280), 3);
        assert_eq!(npl(-3), 2);
        assert_eq!(npl(0), 1);
        assert_eq!(npl(999_999), 6);
    }

    #[test]
    fn tbx5_converts_seconds() {
        // 1h 1m 1.5s
        assert_eq!(tbx5(false, 3661.5), (' ', 0, 1, 1, 1.5));
        // 1d 1h 1m 1s（DODAY 关闭时小时累计）
        assert_eq!(tbx5(false, 90061.0), (' ', 0, 25, 1, 1.0));
        assert_eq!(tbx5(true, 90061.0), (' ', 1, 1, 1, 1.0));
        // 负时间
        assert_eq!(tbx5(true, -90061.0), ('-', 1, 1, 1, 1.0));
    }

    #[test]
    fn tbx6_selects_fields_by_tscale() {
        // 1d 2h 3m 4.9s
        let (iv, rv, wr) = tbx6(true, false, 1, 1, 2, 3, 4.9);
        assert_eq!(iv, [1, 2, 3]);
        assert!((rv - 4.9).abs() < 1e-6);
        assert_eq!(wr, [true, true, true, true]);
        // 分钟级：舍掉秒，但 4.9s < 30s 不进位
        let (iv, rv, wr) = tbx6(true, false, 60, 1, 2, 3, 4.9);
        assert_eq!(iv, [1, 2, 3]);
        assert_eq!(rv, 0.0);
        assert_eq!(wr, [true, true, true, false]);
        // 分钟级：58.6s → 进位到分
        let (iv, _, _) = tbx6(true, false, 60, 1, 2, 3, 58.6);
        assert_eq!(iv, [1, 2, 4]);
        // 小时级：mm 清零
        let (iv, _, wr) = tbx6(true, false, 3600, 1, 2, 3, 0.0);
        assert_eq!(iv, [1, 2, 0]);
        assert_eq!(wr, [true, true, false, false]);
        // 天级：只写 DD
        let (iv, _, wr) = tbx6(true, false, 86400, 1, 2, 3, 0.0);
        assert_eq!(iv, [1, 0, 0]);
        assert_eq!(wr, [true, false, false, false]);
        // 秒级舍入跨分：59.999 → 分 +1、时 +1、日 +1
        let (iv, _, _) = tbx6(true, false, 60, 1, 23, 59, 59.999);
        assert_eq!(iv, [2, 0, 0]);
    }

    #[test]
    fn tbx7_formats_fields_with_superscripts() {
        // DHMS：符号挂在 DD（SIGNF=D）、MM 带前导零
        let (t, last) = tbx7(
            SupTyp::Dhms,
            'D',
            '-',
            &[2, 5, 3],
            0.0,
            &[true, true, true, false],
            0,
            true,
        );
        assert_eq!(t, "-2\\ud\\d05\\uh\\d03\\um\\d");
        assert_eq!(last, 14, "MM 字段起始偏移");
        // 无上标：尾部占位被删
        let (t, _) = tbx7(
            SupTyp::None,
            'H',
            ' ',
            &[0, 1, 30],
            0.0,
            &[false, true, true, false],
            0,
            true,
        );
        assert_eq!(t, "01\\u \\d30");
        // SIGNF=H 时符号挂在 HH
        let (t, _) = tbx7(
            SupTyp::Dhms,
            'H',
            '-',
            &[0, 1, 30],
            0.0,
            &[false, true, true, false],
            0,
            true,
        );
        assert_eq!(t, "-01\\uh\\d30\\um\\d");
        // 秒小数：原版 FMAX = 1+2+SPREC 把上标与小数截掉，
        // 实际只渲染整数秒 + '.' + 退格（忠实保留）
        let (t, _) = tbx7(
            SupTyp::None,
            'S',
            ' ',
            &[0, 0, 0],
            7.25,
            &[false, false, false, true],
            2,
            true,
        );
        assert_eq!(t, "07.\\b");
    }

    #[test]
    fn tbox_without_z_matches_box() {
        let mut a = dev();
        a.env(0.0, 3600.0, 0.0, 10.0, 0, 0);
        a.box_("BCNST", 0.0, 0, "BCNST", 0.0, 0);
        let n_box = a.drv.prims_len();
        let mut b = dev();
        b.env(0.0, 3600.0, 0.0, 10.0, 0, 0);
        b.tbox("BCNST", 0.0, 0, "BCNST", 0.0, 0);
        assert_eq!(b.drv.prims_len(), n_box, "无 Z 选项时与 PGBOX 等价");
        assert!(b.warnings().is_empty());
    }

    #[test]
    fn tbox_time_labels_add_glyphs() {
        let mut a = dev();
        a.env(0.0, 3600.0, 0.0, 10.0, 0, 0);
        a.box_("BCNST", 600.0, 0, "BCNST", 0.0, 0);
        let n_box = a.drv.prims_len();
        let mut b = dev();
        b.env(0.0, 3600.0, 0.0, 10.0, 0, 0);
        b.tbox("BCNSTZ", 600.0, 0, "BCNST", 0.0, 0);
        assert!(b.drv.prims_len() > n_box, "时间标签应增加字形笔画");
        assert!(b.warnings().is_empty());
    }

    #[test]
    fn tbox_warns_on_tiny_interval() {
        let mut d = dev();
        d.env(0.0, 0.0005, 0.0, 1.0, 0, 0);
        d.tbox("BCNSTZ", 0.0, 0, "BCNST", 0.0, 0);
        assert!(
            d.warnings()
                .iter()
                .any(|w| w.contains("X-axis time interval too small")),
            "{:?}",
            d.warnings()
        );
    }

    #[test]
    fn tbox_warns_on_absurd_tick_count() {
        let mut d = dev();
        d.env(0.0, 3600.0, 0.0, 10.0, 0, 0);
        d.tbox("BCNSTZ", 0.001, 0, "BCNST", 0.0, 0);
        assert!(
            d.warnings().iter().any(|w| w.contains("storage exhausted")),
            "{:?}",
            d.warnings()
        );
    }

    #[test]
    fn tbox_user_tick_too_small_warns() {
        let mut d = dev();
        d.env(0.0, 3600.0, 0.0, 10.0, 0, 0);
        d.tbox("BCNSTZ", 0.0005, 0, "BCNST", 0.0, 0);
        assert!(
            d.warnings().iter().any(|w| w.contains("too small")),
            "{:?}",
            d.warnings()
        );
    }
}
