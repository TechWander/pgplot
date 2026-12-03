//! 视口/窗口/标签例程的 Fortran ABI 符号。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{fsub, fval, mk_cstr};

fsub! {
    /// `PGQWIN(...)`：查询窗口（全指针出参）。
    pgqwin_ (x1: *mut f32, x2: *mut f32, y1: *mut f32, y2: *mut f32) => (pgpl_ffi::pgqwin(x1,x2,y1,y2));
    /// `PGQSUBP(NX,NY)`：查询面板细分。
    pgqsubp_ (nx: *mut c_int, ny: *mut c_int) => (pgpl_ffi::pgqsubp(nx,ny));
    /// `PGQPAN(NX1,NX2,NY1,NY2)`：查询面板位置。
    pgqpan_ (nx1: *mut c_int, nx2: *mut c_int, ny1: *mut c_int, ny2: *mut c_int) => (pgpl_ffi::pgqpan(nx1,nx2,ny1,ny2));
    /// `PGQPAP(WIDTH,ASPECT)`：查询图纸尺寸。
    pgqpap_ (width: *mut f32, aspect: *mut f32) => (pgpl_ffi::pgqpap(width,aspect));
}

fval! {
    /// `PGENV(XMIN,XMAX,YMIN,YMAX,JUST,AXIS)`。
    pgenv_ (
        xmin: *mut f32, xmax: *mut f32, ymin: *mut f32, ymax: *mut f32,
        just: *mut c_int, axis: *mut c_int,
    ) => (pgpl_ffi::pgenv(*xmin, *xmax, *ymin, *ymax, *just, *axis));
    /// `PGSVP(...)`：相对坐标视口。
    pgsvp_ (xleft: *mut f32, xright: *mut f32, ybot: *mut f32, ytop: *mut f32)
        => (pgpl_ffi::pgsvp(*xleft, *xright, *ybot, *ytop));
    /// `PGVSIZ(...)`：绝对坐标视口。
    pgvsiz_ (xleft: *mut f32, xright: *mut f32, ybot: *mut f32, ytop: *mut f32)
        => (pgpl_ffi::pgvsiz(*xleft, *xright, *ybot, *ytop));
    /// `PGVSTD`：恢复标准视口。
    pgvstd_ () => (pgpl_ffi::pgvstd());
    /// `PGSWIN(...)`：设置世界坐标窗口。
    pgswin_ (x1: *mut f32, x2: *mut f32, y1: *mut f32, y2: *mut f32)
        => (pgpl_ffi::pgswin(*x1, *x2, *y1, *y2));
    /// `PGWNAD(...)`：按需调整窗口（等比例）。
    pgwnad_ (x1: *mut f32, x2: *mut f32, y1: *mut f32, y2: *mut f32)
        => (pgpl_ffi::pgwnad(*x1, *x2, *y1, *y2));
    /// `PGSUBP(NXSUB,NYSUB)`：面板细分。
    pgsubp_ (nxsub: *mut c_int, nysub: *mut c_int) => (pgpl_ffi::pgsubp(*nxsub, *nysub));
    /// `PGPANI(NXC,NYC)`：面板跳移。
    pgpani_ (nxc: *mut c_int, nyc: *mut c_int) => (pgpl_ffi::pgpani(*nxc, *nyc));
    /// `PGPAP(WIDTH,ASPECT)`：图纸尺寸。
    pgpap_ (width: *mut f32, aspect: *mut f32) => (pgpl_ffi::pgpap(*width, *aspect));
    /// `PGQVP(UNITS,...)`：查询视口。
    pgqvp_ (units: *mut c_int, x1: *mut f32, x2: *mut f32, y1: *mut f32, y2: *mut f32)
        => (pgpl_ffi::pgqvp(*units, x1, x2, y1, y2));
    /// `PGQVSZ(UNITS,...)`：查询虚拟屏幕。
    pgqvsz_ (units: *mut c_int, x1: *mut f32, x2: *mut f32, y1: *mut f32, y2: *mut f32)
        => (pgpl_ffi::pgqvsz(*units, x1, x2, y1, y2));
    /// `PGSCRL(DX,DY)`：平移窗口。
    pgscrl_ (dx: *mut f32, dy: *mut f32) => (pgpl_ffi::pgscrl(*dx, *dy));
    /// `PGETXT`：回到文本模式。
    pgetxt_ () => (pgpl_ffi::pgetxt());
    /// `PGVASP(...)`：等比例视口（本库移植名）。
    pgvasp_ (xleft: *mut f32, xright: *mut f32, ybot: *mut f32, ytop: *mut f32)
        => (pgpl_ffi::pgvasp(*xleft, *xright, *ybot, *ytop));
}

/// `PGLAB(XLBL,YLBL,TXLBL)`：三个字符实参，隐藏长度依次在末尾。
#[no_mangle]
pub extern "C" fn pglab_(
    xlbl: *const c_char,
    ylbl: *const c_char,
    txlbl: *const c_char,
    l1: isize,
    l2: isize,
    l3: isize,
) {
    let (a, b, c) = (mk_cstr(xlbl, l1), mk_cstr(ylbl, l2), mk_cstr(txlbl, l3));
    pgpl_ffi::pglab(a.as_ptr(), b.as_ptr(), c.as_ptr());
}

/// `PGMTXT(SIDE,DISP,COORD,FJUST,TEXT)`。
#[no_mangle]
pub extern "C" fn pgmtxt_(
    side: *const c_char,
    disp: *mut f32,
    coord: *mut f32,
    fjust: *mut f32,
    text: *const c_char,
    l1: isize,
    l2: isize,
) {
    let (s, t) = (mk_cstr(side, l1), mk_cstr(text, l2));
    // SAFETY: 标量实参均为调用方变量地址
    unsafe {
        pgpl_ffi::pgmtxt(s.as_ptr(), *disp, *coord, *fjust, t.as_ptr());
    }
}

/// `PGPTXT(X,Y,ANGLE,FJUST,TEXT)`。
#[no_mangle]
pub extern "C" fn pgptxt_(
    x: *mut f32,
    y: *mut f32,
    angle: *mut f32,
    fjust: *mut f32,
    text: *const c_char,
    len: isize,
) {
    let t = mk_cstr(text, len);
    unsafe {
        pgpl_ffi::pgptxt(*x, *y, *angle, *fjust, t.as_ptr());
    }
}

/// `PGQTXT(X,Y,ANGLE,FJUST,TEXT,XARR,YARR)`：四角坐标输出数组由
/// 调用方保证 4 元素。
#[no_mangle]
pub extern "C" fn pgqtxt_(
    x: *mut f32,
    y: *mut f32,
    angle: *mut f32,
    fjust: *mut f32,
    text: *const c_char,
    xarr: *mut f32,
    yarr: *mut f32,
    len: isize,
) {
    let t = mk_cstr(text, len);
    unsafe {
        pgpl_ffi::pgqtxt(*x, *y, *angle, *fjust, t.as_ptr(), xarr, yarr);
    }
}

/// `PGNOTE(X,Y,TEXT)`（本库移植名，等价 `PGPTXT` 的水平书写）。
#[no_mangle]
pub extern "C" fn pgnote_(x: *mut f32, y: *mut f32, text: *const c_char, len: isize) {
    let t = mk_cstr(text, len);
    unsafe {
        pgpl_ffi::pgnote(*x, *y, t.as_ptr());
    }
}
