//! 画图与工具例程的 Fortran ABI 符号。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{fput, fsub, fval, mk_cstr};

fsub! {
    /// `PGQPOS(X,Y)`：查询笔位置（C 层即指针出参）。
    pgqpos_ (xpos: *mut f32, ypos: *mut f32) => (pgpl_ffi::pgqpos(xpos,ypos));
}

fval! {
    /// `PGTEXT(X,Y,TEXT)` 之外的纯标量画图例程（数组参数原样转发）。
    pgmove_ (x: *mut f32, y: *mut f32) => (pgpl_ffi::pgmove(*x, *y));
    pgdraw_ (x: *mut f32, y: *mut f32) => (pgpl_ffi::pgdraw(*x, *y));
    pgline_ (n: *mut c_int, xpt: *mut f32, ypt: *mut f32)
        => (pgpl_ffi::pgline(*n, xpt, ypt));
    pgpt_ (n: *mut c_int, xpt: *mut f32, ypt: *mut f32, symbol: *mut c_int)
        => (pgpl_ffi::pgpt(*n, xpt, ypt, *symbol));
    pgpnts_ (n: *mut c_int, x: *mut f32, y: *mut f32, symbol: *mut c_int, ns: *mut c_int)
        => (pgpl_ffi::pgpnts(*n, x, y, symbol, *ns));
    pgpoly_ (n: *mut c_int, xpt: *mut f32, ypt: *mut f32)
        => (pgpl_ffi::pgpoly(*n, xpt, ypt));
    pgarro_ (x1: *mut f32, y1: *mut f32, x2: *mut f32, y2: *mut f32)
        => (pgpl_ffi::pgarro(*x1, *y1, *x2, *y2));
    pgcirc_ (xcent: *mut f32, ycent: *mut f32, radius: *mut f32)
        => (pgpl_ffi::pgcirc(*xcent, *ycent, *radius));
    pgrect_ (x1: *mut f32, x2: *mut f32, y1: *mut f32, y2: *mut f32)
        => (pgpl_ffi::pgrect(*x1, *x2, *y1, *y2));
    pgerr1_ (dir: *mut c_int, x: *mut f32, y: *mut f32, e: *mut f32, t: *mut f32)
        => (pgpl_ffi::pgerr1(*dir, *x, *y, *e, *t));
    pgerrb_ (
        dir: *mut c_int, n: *mut c_int, xpt: *mut f32, ypt: *mut f32,
        e: *mut f32, t: *mut f32,
    ) => (pgpl_ffi::pgerrb(*dir, *n, xpt, ypt, e, *t));
    pgerrx_ (n: *mut c_int, x1: *mut f32, x2: *mut f32, y: *mut f32, t: *mut f32)
        => (pgpl_ffi::pgerrx(*n, x1, x2, y, *t));
    pgerry_ (n: *mut c_int, x: *mut f32, y1: *mut f32, y2: *mut f32, t: *mut f32)
        => (pgpl_ffi::pgerry(*n, x, y1, y2, *t));
    pgbin_ (n: *mut c_int, xpt: *mut f32, data: *mut f32, center: *mut c_int)
        => (pgpl_ffi::pgbin(*n, xpt, data, *center));
    pghist_ (
        n: *mut c_int, data: *mut f32, datmin: *mut f32, datmax: *mut f32,
        nbin: *mut c_int, pgflag: *mut c_int,
    ) => (pgpl_ffi::pghist(*n, data, *datmin, *datmax, *nbin, *pgflag));
    pgsave_ () => (pgpl_ffi::pgsave());
    /// `PGUNSA`：恢复 `PGSAVE` 保存的图元。
    pgunsa_ () => (pgpl_ffi::pgunsa());
    /// `PGIDEN`：绘制标识文字（原版为无参子程序，内部自造文本）。
    pgiden_ () => (pgpl_ffi::pgiden());
    /// `PGRND(X,NSUB)`：向上取整（浮点返回值走 SSE，与 C 相同）。
    pgrnd_ (x: *mut f32, nsub: *mut c_int) -> f32 => (pgpl_ffi::pgrnd(*x, nsub));
    /// `PGRNGE(X1,X2,XLO,XHI)`。
    pgrnge_ (x1: *mut f32, x2: *mut f32, xlo: *mut f32, xhi: *mut f32)
        => (pgpl_ffi::pgrnge(*x1, *x2, xlo, xhi));
}

/// `PGTEXT(X,Y,TEXT)`。
#[no_mangle]
pub extern "C" fn pgtext_(x: *mut f32, y: *mut f32, text: *const c_char, len: isize) {
    let t = mk_cstr(text, len);
    unsafe {
        pgpl_ffi::pgtext(*x, *y, t.as_ptr());
    }
}

/// `PGBOX(XOPT,XTICK,NXSUB,YOPT,YTICK,NYSUB)`。
#[no_mangle]
pub extern "C" fn pgbox_(
    xopt: *const c_char,
    xtick: *mut f32,
    nxsub: *mut c_int,
    yopt: *const c_char,
    ytick: *mut f32,
    nysub: *mut c_int,
    l1: isize,
    l2: isize,
) {
    let (x, y) = (mk_cstr(xopt, l1), mk_cstr(yopt, l2));
    unsafe {
        pgpl_ffi::pgbox(x.as_ptr(), *xtick, *nxsub, y.as_ptr(), *ytick, *nysub);
    }
}

/// `PGTBOX(...)`：同 `PGBOX`，不画边框。
#[no_mangle]
pub extern "C" fn pgtbox_(
    xopt: *const c_char,
    xtick: *mut f32,
    nxsub: *mut c_int,
    yopt: *const c_char,
    ytick: *mut f32,
    nysub: *mut c_int,
    l1: isize,
    l2: isize,
) {
    let (x, y) = (mk_cstr(xopt, l1), mk_cstr(yopt, l2));
    unsafe {
        pgpl_ffi::pgtbox(x.as_ptr(), *xtick, *nxsub, y.as_ptr(), *ytick, *nysub);
    }
}

/// `PGAXIS(OPT,X1,Y1,X2,Y2,V1,V2,STEP,NSUB,DMAJL,DMAJR,FMIN,DISP,ORIENT)`。
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn pgaxis_(
    opt: *const c_char,
    x1: *mut f32,
    y1: *mut f32,
    x2: *mut f32,
    y2: *mut f32,
    v1: *mut f32,
    v2: *mut f32,
    step: *mut f32,
    nsub: *mut c_int,
    dmajl: *mut f32,
    dmajr: *mut f32,
    fmin: *mut f32,
    disp: *mut f32,
    orient: *mut f32,
    len: isize,
) {
    let o = mk_cstr(opt, len);
    unsafe {
        pgpl_ffi::pgaxis(
            o.as_ptr(),
            *x1,
            *y1,
            *x2,
            *y2,
            *v1,
            *v2,
            *step,
            *nsub,
            *dmajl,
            *dmajr,
            *fmin,
            *disp,
            *orient,
        );
    }
}

/// `PGTICK(X1,Y1,X2,Y2,V,TIKL,TIKR,DISP,ORIENT,STR)`。
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn pgtick_(
    x1: *mut f32,
    y1: *mut f32,
    x2: *mut f32,
    y2: *mut f32,
    v: *mut f32,
    tikl: *mut f32,
    tikr: *mut f32,
    disp: *mut f32,
    orient: *mut f32,
    str_: *const c_char,
    len: isize,
) {
    let s = mk_cstr(str_, len);
    unsafe {
        pgpl_ffi::pgtick(
            *x1,
            *y1,
            *x2,
            *y2,
            *v,
            *tikl,
            *tikr,
            *disp,
            *orient,
            s.as_ptr(),
        );
    }
}

/// `PGLEN(UNITS,STRING,XLEN,YLEN)`。
#[no_mangle]
pub extern "C" fn pglen_(
    units: *mut c_int,
    string: *const c_char,
    xlen: *mut f32,
    ylen: *mut f32,
    len: isize,
) {
    let s = mk_cstr(string, len);
    pgpl_ffi::pglen(unsafe { *units }, s.as_ptr(), xlen, ylen);
}

/// `PGNUMB(MM,PP,FORM,STRING,NC)`：输出定长串 + 实际长度。
///
/// 注意隐藏串长 `lstr` 在参数表末尾；`nc` 为普通整型出参。
#[no_mangle]
pub extern "C" fn pgnumb_(
    mm: *mut c_int,
    pp: *mut c_int,
    form: *mut c_int,
    string: *mut c_char,
    nc: *mut c_int,
    lstr: isize,
) {
    // 借助 C 层的格式化，再转写为 Fortran 定长串
    let mut buf = [0 as c_char; 64];
    let mut n: c_int = 64;
    pgpl_ffi::pgnumb(
        unsafe { *mm },
        unsafe { *pp },
        unsafe { *form },
        buf.as_mut_ptr(),
        &mut n,
    );
    // SAFETY: C 层回写的 n 为实际字符串长度（含截断情形）
    let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n.max(0) as usize) };
    let s = String::from_utf8_lossy(bytes);
    fput(string, lstr, &s);
    unsafe { *nc = s.len() as c_int };
}
