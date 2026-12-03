//! 画图与工具例程（`pgline`/`pgpt`/`pgpoly`/`pgbox`/`pgnumb`/…）。
//!
//! 对应原版 `pgtext.f`/`pgmove.f`/`pgdraw.f`/`pgline.f`/`pgpt.f`/
//! `pgpnts.f`/`pgpoly.f`/`pgarro.f`/`pgcirc.f`/`pgrect.f`/`pgerr*.f`/
//! `pgbin.f`/`pghist.f`/`pgiden.f`/`pgsave.f`/`pgunsa.f`/`pgbox.f`/
//! `pgtbox.f`/`pgaxis.f`/`pgtick.f`/`pglen.f`/`pgqpos.f`/`pgnumb.f`/
//! `pgrnd.f`/`pgrnge.f` 的 C 接口。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{c_str, f32_to_f64, f32s, ffi, guard, i32s, put_f32, sess};

ffi! {
    /// `PGTEXT(X,Y,TEXT)`：世界坐标文本（中心对齐）。
    pgtext / cpgtext (x: f32, y: f32, text: *const c_char) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.text(x as f64, y as f64, &c_str(text));
            }
        })
    }

    /// `PGMOVE(X,Y)`：抬笔移动（世界坐标）。
    pgmove / cpgmove (x: f32, y: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.move_to_wc(x as f64, y as f64);
            }
        })
    }

    /// `PGDRAW(X,Y)`：落笔画线（世界坐标）。
    pgdraw / cpgdraw (x: f32, y: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.draw_to_wc(x as f64, y as f64);
            }
        })
    }

    /// `PGLINE(N,XPT,YPT)`：折线。
    pgline / cpgline (n: c_int, xpt: *const f32, ypt: *const f32) {
        guard(move || {
            let x = f32_to_f64(xpt, n);
            let y = f32_to_f64(ypt, n);
            if let Some(d) = sess().current_mut() {
                d.line(&x, &y, false);
            }
        })
    }

    /// `PGPT(N,XPT,YPT,SYMBOL)`：数据点。
    pgpt / cpgpt (n: c_int, xpt: *const f32, ypt: *const f32, symbol: c_int) {
        guard(move || {
            let x = f32_to_f64(xpt, n);
            let y = f32_to_f64(ypt, n);
            if let Some(d) = sess().current_mut() {
                d.pt(&x, &y, symbol);
            }
        })
    }

    /// `PGPT1(XPT,YPT,SYMBOL)`：绘制单个数据点（原版即 `PGPT(1,…)`，
    /// 同时改变笔位置）。
    pgpt1 / cpgpt1 (xpt: f32, ypt: f32, symbol: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.pt(&[xpt as f64], &[ypt as f64], symbol);
            }
        })
    }

    /// `PGPNTS(N,X,Y,SYMBOL,NS)`：逐点指定符号（`NS` 为 `SYMBOL` 长度，
    /// 不足时循环）。
    pgpnts / cpgpnts (n: c_int, x: *const f32, y: *const f32, symbol: *const c_int, ns: c_int) {
        guard(move || {
            let xv = f32_to_f64(x, n);
            let yv = f32_to_f64(y, n);
            let syms: Vec<i32> = i32s(symbol, ns).to_vec();
            if let Some(d) = sess().current_mut() {
                d.pnts(&xv, &yv, &syms, ns as usize);
            }
        })
    }

    /// `PGPOLY(N,XPT,YPT)`：填充多边形（按当前填充样式）。
    pgpoly / cpgpoly (n: c_int, xpt: *const f32, ypt: *const f32) {
        guard(move || {
            let x = f32_to_f64(xpt, n);
            let y = f32_to_f64(ypt, n);
            if let Some(d) = sess().current_mut() {
                d.poly(&x, &y, false);
            }
        })
    }

    /// `PGARRO(X1,Y1,X2,Y2)`：箭头。
    pgarro / cpgarro (x1: f32, y1: f32, x2: f32, y2: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.arro(x1 as f64, y1 as f64, x2 as f64, y2 as f64);
            }
        })
    }

    /// `PGCIRC(XCENT,YCENT,RADIUS)`：圆。
    pgcirc / cpgcirc (xcent: f32, ycent: f32, radius: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.circ(xcent as f64, ycent as f64, radius as f64);
            }
        })
    }

    /// `PGRECT(X1,X2,Y1,Y2)`：矩形。
    pgrect / cpgrect (x1: f32, x2: f32, y1: f32, y2: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.rect(x1 as f64, x2 as f64, y1 as f64, y2 as f64);
            }
        })
    }

    /// `PGERR1(DIR,X,Y,E,T)`：单点误差棒。
    pgerr1 / cpgerr1 (dir: c_int, x: f32, y: f32, e: f32, t: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.err1(dir, x as f64, y as f64, e as f64, t as f64);
            }
        })
    }

    /// `PGERRB(DIR,N,XPT,YPT,E,T)`：带误差数组（`T` 为末端刻线长）。
    pgerrb / cpgerrb (dir: c_int, n: c_int, xpt: *const f32, ypt: *const f32, e: *const f32, t: f32) {
        guard(move || {
            let x = f32_to_f64(xpt, n);
            let y = f32_to_f64(ypt, n);
            let ev = f32_to_f64(e, n);
            if let Some(d) = sess().current_mut() {
                d.errb(dir, &x, &y, &ev, t as f64);
            }
        })
    }

    /// `PGERRX(N,X1,X2,Y,T)`：水平误差棒。
    pgerrx / cpgerrx (n: c_int, x1: *const f32, x2: *const f32, y: *const f32, t: f32) {
        guard(move || {
            let a = f32_to_f64(x1, n);
            let b = f32_to_f64(x2, n);
            let yv = f32_to_f64(y, n);
            if let Some(d) = sess().current_mut() {
                d.errx(&a, &b, &yv, t as f64);
            }
        })
    }

    /// `PGERRY(N,X,Y1,Y2,T)`：垂直误差棒。
    pgerry / cpgerry (n: c_int, x: *const f32, y1: *const f32, y2: *const f32, t: f32) {
        guard(move || {
            let xv = f32_to_f64(x, n);
            let a = f32_to_f64(y1, n);
            let b = f32_to_f64(y2, n);
            if let Some(d) = sess().current_mut() {
                d.erry(&xv, &a, &b, t as f64);
            }
        })
    }

    /// `PGBIN(N,XPT,DATA,CENTER)`：直方（阶梯图；`center` 为 `Logical`）。
    pgbin / cpgbin (n: c_int, xpt: *const f32, data: *const f32, center: c_int) {
        guard(move || {
            let x = f32_to_f64(xpt, n);
            let v = f32_to_f64(data, n);
            if let Some(d) = sess().current_mut() {
                d.bin(&x, &v, center != 0);
            }
        })
    }

    /// `PGHIST(N,DATA,DATMIN,DATMAX,NBIN,PGFLAG)`：统计直方图。
    pghist / cpghist (n: c_int, data: *const f32, datmin: f32, datmax: f32, nbin: c_int, pgflag: c_int) {
        guard(move || {
            let v = f32s(data, n).to_vec();
            if let Some(d) = sess().current_mut() {
                d.hist(&v, datmin as f64, datmax as f64, nbin, pgflag);
            }
        })
    }

    /// `PGIDEN()`：日期/时间签名（原版无参）。
    pgiden / cpgiden () {
        guard(|| {
            if let Some(d) = sess().current_mut() {
                d.iden("");
            }
        })
    }

    /// `PGSAVE`：压入属性栈。
    pgsave / cpgsave () {
        guard(|| {
            if let Some(d) = sess().current_mut() {
                d.save();
            }
        })
    }

    /// `PGUNSA`：弹出属性栈（原版 Fortran 名即 `PGUNSA`）。
    pgunsa / cpgunsa () {
        guard(|| {
            if let Some(d) = sess().current_mut() {
                d.unsave();
            }
        })
    }

    /// `PGBOX(XOPT,XTICK,NXSUB,YOPT,YTICK,NYSUB)`：画边框与刻度。
    pgbox / cpgbox (xopt: *const c_char, xtick: f32, nxsub: c_int, yopt: *const c_char, ytick: f32, nysub: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.box_(&c_str(xopt), xtick as f64, nxsub, &c_str(yopt), ytick as f64, nysub);
            }
        })
    }

    /// `PGTBOX(XOPT,XTICK,NXSUB,YOPT,YTICK,NYSUB)`：时间轴边框。
    pgtbox / cpgtbox (xopt: *const c_char, xtick: f32, nxsub: c_int, yopt: *const c_char, ytick: f32, nysub: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.tbox(&c_str(xopt), xtick as f64, nxsub, &c_str(yopt), ytick as f64, nysub);
            }
        })
    }

    /// `PGAXIS(OPT,…)`：任意方向坐标轴（14 参，全 `REAL` 除 `OPT`/`NSUB`）。
    #[allow(clippy::too_many_arguments)]
    pgaxis / cpgaxis (
        opt: *const c_char, x1: f32, y1: f32, x2: f32, y2: f32,
        v1: f32, v2: f32, step: f32, nsub: c_int,
        dmajl: f32, dmajr: f32, fmin: f32, disp: f32, orient: f32,
    ) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.axis(
                    &c_str(opt),
                    x1 as f64, y1 as f64, x2 as f64, y2 as f64,
                    v1 as f64, v2 as f64, step as f64, nsub,
                    dmajl, dmajr, fmin, disp, orient,
                );
            }
        })
    }

    /// `PGTICK(X1,Y1,X2,Y2,V,TIKL,TIKR,DISP,ORIENT,STR)`：单刻度。
    #[allow(clippy::too_many_arguments)]
    pgtick / cpgtick (
        x1: f32, y1: f32, x2: f32, y2: f32, v: f32,
        tikl: f32, tikr: f32, disp: f32, orient: f32, str_: *const c_char,
    ) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.tick(
                    x1 as f64, y1 as f64, x2 as f64, y2 as f64,
                    v as f64, tikl as f64, tikr as f64,
                    disp as f64, orient as f64, &c_str(str_),
                );
            }
        })
    }

    /// `PGLEN(UNITS,STRING,XLEN,YLEN)`：字符串尺寸（当前字符高）。
    pglen / cpglen (units: c_int, string: *const c_char, xlen: *mut f32, ylen: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (w, h) = d.len(units, &c_str(string));
                put_f32(xlen, w);
                put_f32(ylen, h);
            }
        })
    }

    /// `PGQPOS(XPOS,YPOS)`：当前笔位置（世界坐标）。
    pgqpos / cpgqpos (xpos: *mut f32, ypos: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (x, y) = d.pen_wc();
                put_f32(xpos, x as f32);
                put_f32(ypos, y as f32);
            }
        })
    }
}

/// `PGNUMB(MM,PP,FORM,STRING,NC)`：把 `MM*10^PP` 格式化为可绘字符串。
///
/// `FORM`：`0` 自动（量级 ∈ [10^-2, 10^4) 用小数，否则指数）、`1` 小数、
/// `2` 指数。指数部分使用 `\x`（乘号）、`\u`（上标）转义。`NC` 为输出
/// 字符数；缓冲不足时写 `*` 并返回 1（原版语义）。
///
/// 这是对原版 `pgnumb.f` 的独立复刻（纯格式化，不依赖设备状态）。
#[no_mangle]
pub extern "C" fn pgnumb(mm: c_int, pp: c_int, form: c_int, string: *mut c_char, nc: *mut c_int) {
    let cap = if nc.is_null() { 0 } else { unsafe { *nc } };
    // 原版：NC > LEN(STRING) 时输出 '*'（不截断）
    let mut s = numb(mm, pp, form);
    if s.len() + 1 > cap as usize {
        s = "*".to_string();
    }
    crate::put_cstr(string, cap, &s);
    put_i32_impl(nc, s.len() as c_int);
}

/// `cpgnumb`：同 [`pgnumb`]（原版 C 包装名）。
#[no_mangle]
pub extern "C" fn cpgnumb(mm: c_int, pp: c_int, form: c_int, string: *mut c_char, nc: *mut c_int) {
    pgnumb(mm, pp, form, string, nc);
}

/// `PGRND(X,NSUB)`：向上取整到最近的"整数"（1/2/5×10^n），返回值并把
/// `NSUB` 更新为建议细分数（2 或 5）。`x=0` 返回 0、`NSUB=2`。
#[no_mangle]
pub extern "C" fn pgrnd(x: f32, nsub: *mut c_int) -> f32 {
    let (v, n) = rnd(x);
    crate::put_i32(nsub, n);
    v
}

/// `cpgrnd`：同 [`pgrnd`]。
#[no_mangle]
pub extern "C" fn cpgrnd(x: f32, nsub: *mut c_int) -> f32 {
    pgrnd(x, nsub)
}

/// `PGRNGE(X1,X2,XLO,XHI)`：区间两端各留 10% 余量（原版 `pgrnge.f`
/// 纯放缩公式；内核 `image::rnge` 额外把 0 钳入范围，语义不同）。
#[no_mangle]
pub extern "C" fn pgrnge(x1: f32, x2: f32, xlo: *mut f32, xhi: *mut f32) {
    let d = 0.1 * (x2 as f64 - x1 as f64);
    put_f32(xlo, (x1 as f64 - d) as f32);
    put_f32(xhi, (x2 as f64 + d) as f32);
}

/// `cpgrnge`：同 [`pgrnge`]。
#[no_mangle]
pub extern "C" fn cpgrnge(x1: f32, x2: f32, xlo: *mut f32, xhi: *mut f32) {
    pgrnge(x1, x2, xlo, xhi);
}

/// `NC` 的指针写入（空指针忽略）。
fn put_i32_impl(p: *mut c_int, v: c_int) {
    if !p.is_null() {
        // SAFETY: 输出参数，调用方保证可写
        unsafe { *p = v };
    }
}

/// `pgnumb.f` 的格式化核心（见 [`pgnumb`] 文档）。
///
/// 逐步复刻原版：① 先全局剥离尾零并同步增大 `P`；② `P>=0` 且总宽
/// 不超阈值（FORM=0 → 4，FORM=1 → 10）时补零成整数；③ FORM≠2 且
/// 小数点可落在数字串内部时插小数点；④ 否则转指数形式（尾数为 1
/// 时省略 `1\x`），上标前补 `\u`、后补 `\d`。
fn numb(mm: c_int, pp: c_int, form: c_int) -> String {
    if mm == 0 {
        return "0".to_string();
    }
    let minus = mm < 0;
    let mut work = mm.unsigned_abs().to_string();
    let mut p = pp;
    // ① 尾部零全局剥离（每剥一个，十幂指数 +1）
    while work.ends_with('0') {
        work.pop();
        p += 1;
    }
    let nbp = work.len() as i32 + p.min(0); // 小数点前位数（P<0 时）
    if p >= 0
        && ((form == 0 && p + work.len() as i32 <= 4) || (form == 1 && p + work.len() as i32 <= 10))
    {
        // ② 整数形式：补 P 个零
        for _ in 0..p {
            work.push('0');
        }
    } else if form != 2 && (1..=4).contains(&nbp) && nbp < work.len() as i32 {
        // ③ 定点：在整数位与余位之间插入小数点
        let i = nbp as usize;
        work = format!("{}.{}", &work[..i], &work[i..]);
    } else {
        // ④ 指数形式
        p += work.len() as i32 - 1;
        if form != 2 && (p == -1 || p == -2) {
            // 接近零的数改用 0.0ddd 定点
            work = format!("{}{}", "0".repeat((-p) as usize), work);
            p = 0;
        }
        if work.len() > 1 {
            work = format!("{}.{}", &work[..1], &work[1..]);
        }
        if p != 0 {
            let mut e = p.to_string();
            if p < 0 {
                e = format!("-{}", -p);
            }
            work = format!("{work}\\x10\\u{e}\\d");
            if work.starts_with("1\\x") {
                work = work[3..].to_string();
            }
        }
    }
    if minus {
        work.insert(0, '-');
    }
    work
}

/// `pgrnd.f` 的取整核心：`frac ∈ (5,10]` → 10、`(2,5]` → 5、`≤2` → 2。
fn rnd(x: f32) -> (f32, c_int) {
    if x == 0.0 {
        return (0.0, 2);
    }
    let xx = x.abs();
    // 10 的量级（向零取整再对负数减一，与原版 ILOG 一致即 floor）
    let xlog = xx.log10();
    let mut ilog = xlog as i32;
    if xlog < 0.0 {
        ilog -= 1;
    }
    let pwr = 10f64.powi(ilog);
    let frac = xx as f64 / pwr;
    // NICE 表：2、5、10（原版顺序），按 frac 阈值选取
    let (nice, nsub) = if frac <= 2.0 {
        (2.0, 2)
    } else if frac <= 5.0 {
        (5.0, 5)
    } else {
        (10.0, 5)
    };
    let v = pwr * nice;
    ((if x < 0.0 { -v } else { v }) as f32, nsub)
}

#[cfg(test)]
mod tests {
    use super::{numb, rnd};

    #[test]
    fn numb_decimal() {
        assert_eq!(numb(123, 0, 1), "123");
        assert_eq!(numb(123, -2, 1), "1.23");
        assert_eq!(numb(123, -4, 1), "0.0123");
        assert_eq!(numb(-123, -1, 1), "-12.3");
        assert_eq!(numb(5, 3, 1), "5000");
        assert_eq!(numb(0, -3, 1), "0");
        // 尾零省略（原版规则 a）
        assert_eq!(numb(1200, -2, 1), "12");
        assert_eq!(numb(100, -3, 1), "0.1");
        assert_eq!(numb(120, -1, 1), "12");
    }

    #[test]
    fn numb_auto_switch() {
        // 0.001 走指数、10000 走指数、9999 走小数
        assert_eq!(numb(1, -3, 0), "10\\u-3\\d");
        assert_eq!(numb(12345, 0, 0), "1.2345\\x10\\u4\\d");
        assert_eq!(numb(9999, 0, 0), "9999");
        assert_eq!(numb(1, -2, 0), "0.01");
    }

    #[test]
    fn numb_exponent_mantissa_one() {
        // 尾数为 1 时省略尾数与乘号
        assert_eq!(numb(1, 5, 2), "10\\u5\\d");
        assert_eq!(numb(250, -1, 2), "2.5\\x10\\u1\\d");
    }

    #[test]
    fn rnd_classic() {
        assert_eq!(rnd(8.7).0, 10.0);
        assert_eq!(rnd(-0.4).0, -0.5);
        assert_eq!(rnd(0.0), (0.0, 2));
        assert_eq!(rnd(3.2), (5.0, 5));
        assert_eq!(rnd(1.9), (2.0, 2));
    }

    #[test]
    fn numb_trailing_zero_restore() {
        // 100×10⁰：剥零得 1×10²，FORM=0 宽度阈值内补回零 → "100"
        assert_eq!(numb(100, 0, 0), "100");
        // 100×10⁻² = 1：剥零后 P=0 无零可补 → "1"
        assert_eq!(numb(100, -2, 1), "1");
        // 1200×10⁻² = 12：剥零后 P=0 → "12"
        assert_eq!(numb(1200, -2, 0), "12");
    }
}
