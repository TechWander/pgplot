//! 旧式/非标准别名的 Fortran ABI 符号。
//!
//! 原版 `libpgplot.a` 提供一批 PGPLOT 5.x 之前遗留的名字（文档中标为
//! "non-standard alias"）以及仅存在于 Fortran 层的回调例程
//! （`PGFUNX`/`PGFUNY`/`PGFUNT`）。为让老代码直接链接，本模块按
//! Fortran 约定再导出这些符号，全部转发到对应的现行例程。
//!
//! 回调实参（`FY` 等）在 gfortran 中按“过程引用描述符”传递：指针
//! 指向存有实际函数地址的字。本层用 [`fn_ref`] 取出该地址后以
//! `extern "C"` 约定调用（gfortran 无 `BIND(C)` 的外部函数入口带
//! 参数描述符，与裸 `extern "C"` 调用并不完全一致——详见
//! [`fn_ref`] 文档中的限制说明）。

use std::ffi::c_char;
use std::ffi::c_int;
use std::mem::transmute;

use crate::{fsub, fval, mk_cstr};

fsub! {
    /// `PGVPORT(...)`：旧式别名（同 `PGSVP`）。
    pgvport_ (xleft: *mut f32, xright: *mut f32, ybot: *mut f32, ytop: *mut f32)
        => (pgpl_ffi::pgsvp(*xleft, *xright, *ybot, *ytop));
    /// `PGVSIZE(...)`：旧式别名（同 `PGVSIZ`）。
    pgvsize_ (xleft: *mut f32, xright: *mut f32, ybot: *mut f32, ytop: *mut f32)
        => (pgpl_ffi::pgvsiz(*xleft, *xright, *ybot, *ytop));
    /// `PGVSTAND`：旧式别名（同 `PGVSTD`）。
    pgvstand_ () => (pgpl_ffi::pgvstd());
    /// `PGADVANCE`：非标准别名（同 `PGPAGE`）。
    pgadvance_ () => (pgpl_ffi::pgpage());
    /// `PGSETC(SIZE)`：内部/旧式例程（同 `PGSCH`）。
    pgsetc_ (size: *mut f32) => (pgpl_ffi::pgsch(*size));
    /// `PGPANL(IX,IY)`：旧式别名（同 `PGPANI`）。
    pgpanl_ (ix: *mut c_int, iy: *mut c_int) => (pgpl_ffi::pgpanl(*ix, *iy));
    /// `PGPT1(XPT,YPT,SYMBOL)`：单点标记。
    pgpt1_ (xpt: *mut f32, ypt: *mut f32, symbol: *mut c_int)
        => (pgpl_ffi::pgpt1(*xpt, *ypt, *symbol));
}

fval! {
    /// `PGPOINT(N,XPT,YPT,SYMBOL)`：旧式别名（同 `PGPT`）。
    pgpoint_ (n: *mut c_int, xpt: *mut f32, ypt: *mut f32, symbol: *mut c_int)
        => (pgpl_ffi::pgpt(*n, xpt, ypt, *symbol));
}

/// `PGWINDOW(X1,X2,Y1,Y2)`：非标准别名（同 `PGSWIN`）。
#[no_mangle]
pub extern "C" fn pgwindow_(x1: *mut f32, x2: *mut f32, y1: *mut f32, y2: *mut f32) {
    unsafe {
        pgpl_ffi::pgswin(*x1, *x2, *y1, *y2);
    }
}

/// `PGBEGIN(UNIT,TYPE,NX,NY)`：旧式别名（同 `PGBEG`）。与 `PGBEG`
/// 同为整数函数，结果经寄存器返回，`TYPE` 为字符实参（指针 + 隐藏串长）。
#[no_mangle]
pub extern "C" fn pgbegin_(
    unit: *mut c_int,
    typ: *const c_char,
    nx: *mut c_int,
    ny: *mut c_int,
    len: isize,
) -> c_int {
    let t = mk_cstr(typ, len);
    unsafe { pgpl_ffi::pgbeg(*unit, t.as_ptr(), *nx, *ny) }
}

/// `PGLABEL(XLBL,YLBL,TXLBL)`：旧式别名（同 `PGLAB`）。
#[no_mangle]
pub extern "C" fn pglabel_(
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

/// `PGMTEXT(SIDE,DISP,COORD,FJUST,TEXT)`：旧式别名（同 `PGMTXT`）。
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn pgmtext_(
    side: *const c_char,
    disp: *mut f32,
    coord: *mut f32,
    fjust: *mut f32,
    text: *const c_char,
    l1: isize,
    l2: isize,
) {
    let (s, t) = (mk_cstr(side, l1), mk_cstr(text, l2));
    unsafe {
        pgpl_ffi::pgmtxt(s.as_ptr(), *disp, *coord, *fjust, t.as_ptr());
    }
}

/// `PGPTEXT(X,Y,ANGLE,FJUST,TEXT)`：旧式别名（同 `PGPTXT`）。
#[no_mangle]
pub extern "C" fn pgptext_(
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

/// `PGCURSE(X,Y,CH)`：非标准别名（同 `PGCURS`）。原版为
/// `INTEGER FUNCTION`，结果寄存器返回；`CH` 尾随隐藏长度。
#[no_mangle]
pub extern "C" fn pgcurse_(x: *mut f32, y: *mut f32, ch: *mut c_char, _len: isize) -> c_int {
    pgpl_ffi::pgcurs(x, y, ch)
}

/// `PGNCURSE(MAXPT,NPT,X,Y,SYMBOL)`：非标准别名（同 `PGNCUR`）。
/// 整数函数，点数寄存器返回。
#[no_mangle]
pub extern "C" fn pgncurse_(
    maxpt: *mut c_int,
    npt: *mut c_int,
    x: *mut f32,
    y: *mut f32,
    symbol: *mut c_int,
) -> c_int {
    unsafe { pgpl_ffi::pgncur(*maxpt, npt, x, y, *symbol) }
}

/// `PGNOTO(RTN)`：内部例程，但原版驱动与用户代码会调用；逻辑结果
/// 经寄存器返回（1=设备已打开，0=未打开）。
#[no_mangle]
pub extern "C" fn pgnoto_(rtn: *const c_char, len: isize) -> c_int {
    let name = mk_cstr(rtn, len);
    // 有活动设备时返回 .TRUE.（原版仅在无设备时打印警告并返回假）
    let mut id: c_int = 0;
    pgpl_ffi::pgqid(&mut id);
    let _ = name;
    if id > 0 {
        1
    } else {
        0
    }
}

/// `PGSIZE(WIDTH,HEIGHT,SHIFTX,SHIFTY,DUMMY)`：过时例程（等价
/// `PGVSIZ(SHIFTX, SHIFTX+WIDTH, SHIFTY, SHIFTY+HEIGHT)`）。参数非法
/// 时静默忽略（原版打印警告）。
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn pgsize_(
    width: *mut f32,
    height: *mut f32,
    shiftx: *mut f32,
    shifty: *mut f32,
    dummy: *mut f32,
) {
    let (w, h, sx, sy, dz) = unsafe { (*width, *height, *shiftx, *shifty, *dummy) };
    if w <= 0.0 || h <= 0.0 || dz != 0.0 {
        return;
    }
    pgpl_ffi::pgvsiz(sx, sx + w, sy, sy + h);
}

/// 取出 Fortran 过程引用实参的入口地址。
///
/// gfortran 把外部过程名作为“描述符指针”传入（首字为函数地址）。
/// 本层以 `extern "C"` 约定调用该地址：仅当用户函数用
/// `bind(C)`/`iso_c_binding` 或 SLCALL 约定编译时才完全可靠，这是
/// 跨语言回调的固有限制（原版同样依赖外部约定一致）。
/// # Safety
/// `p` 必须指向 gfortran 过程引用描述符（或裸函数地址）。
unsafe fn fn_ref(p: *const usize) -> usize {
    // 描述符首字即入口地址；空指针视作无效
    if p.is_null() {
        0
    } else {
        *p
    }
}

/// 以 `REAL f(REAL)` 约定调用取出的函数入口。
/// # Safety
/// 见 [`fn_ref`]：调用方须保证入口地址有效且约定匹配。
unsafe fn call_r1(addr: usize, x: f32) -> f32 {
    let f: extern "C" fn(f32) -> f32 = transmute(addr);
    f(x)
}

/// `PGFUNX(FY,N,XMIN,XMAX,PGFLAG)`：绘制 `Y = FY(X)`。
///
/// `PGFLAG /= 0`：直接按当前窗口画；`PGFLAG == 0`：先取样 1000 点
/// 求范围并 `PGENV` 自动定标（与原版逐行一致）。
#[no_mangle]
pub extern "C" fn pgfunx_(
    fy: *const usize,
    n: *mut c_int,
    xmin: *mut f32,
    xmax: *mut f32,
    pgflag: *mut c_int,
) {
    let (nn, x0, x1, flag) = unsafe { (*n, *xmin, *xmax, *pgflag) };
    if nn < 1 {
        return;
    }
    let addr = unsafe { fn_ref(fy) };
    if addr == 0 {
        return;
    }
    let dt = (x1 - x0) / nn as f32;
    if flag != 0 {
        let y0 = unsafe { call_r1(addr, x0) };
        pgpl_ffi::pgmove(x0, y0);
        for i in 1..=nn {
            let x = x0 + dt * i as f32;
            let y = unsafe { call_r1(addr, x) };
            pgpl_ffi::pgdraw(x, y);
        }
        return;
    }
    // 自动定标：取样上限 1000 点（原版 MAXP）
    let nn = nn.min(1000);
    let mut ys = vec![0.0f32; nn as usize + 1];
    ys[0] = unsafe { call_r1(addr, x0) };
    let (mut ymin, mut ymax) = (ys[0], ys[0]);
    for i in 1..=nn {
        let x = x0 + dt * i as f32;
        ys[i as usize] = unsafe { call_r1(addr, x) };
        ymin = ymin.min(ys[i as usize]);
        ymax = ymax.max(ys[i as usize]);
    }
    let dy = 0.05 * (ymax - ymin);
    if dy == 0.0 {
        ymin -= 1.0;
        ymax += 1.0;
    } else {
        ymin -= dy;
        ymax += dy;
    }
    pgpl_ffi::pgenv(x0, x1, ymin, ymax, 0, 0);
    pgpl_ffi::pgmove(x0, ys[0]);
    for i in 1..=nn {
        pgpl_ffi::pgdraw(x0 + dt * i as f32, ys[i as usize]);
    }
}

/// `PGFUNY(FX,N,YMIN,YMAX,PGFLAG)`：绘制 `X = FX(Y)`。
#[no_mangle]
pub extern "C" fn pgfuny_(
    fx: *const usize,
    n: *mut c_int,
    ymin: *mut f32,
    ymax: *mut f32,
    pgflag: *mut c_int,
) {
    let (nn, y0, y1, flag) = unsafe { (*n, *ymin, *ymax, *pgflag) };
    if nn < 1 {
        return;
    }
    let addr = unsafe { fn_ref(fx) };
    if addr == 0 {
        return;
    }
    let dt = (y1 - y0) / nn as f32;
    if flag != 0 {
        let x0 = unsafe { call_r1(addr, y0) };
        pgpl_ffi::pgmove(x0, y0);
        for i in 1..=nn {
            let y = y0 + dt * i as f32;
            let x = unsafe { call_r1(addr, y) };
            pgpl_ffi::pgdraw(x, y);
        }
        return;
    }
    let nn = nn.min(1000);
    let mut xs = vec![0.0f32; nn as usize + 1];
    xs[0] = unsafe { call_r1(addr, y0) };
    let (mut xmin, mut xmax) = (xs[0], xs[0]);
    for i in 1..=nn {
        let y = y0 + dt * i as f32;
        xs[i as usize] = unsafe { call_r1(addr, y) };
        xmin = xmin.min(xs[i as usize]);
        xmax = xmax.max(xs[i as usize]);
    }
    let dx = 0.05 * (xmax - xmin);
    if dx == 0.0 {
        xmin -= 1.0;
        xmax += 1.0;
    } else {
        xmin -= dx;
        xmax += dx;
    }
    pgpl_ffi::pgenv(xmin, xmax, y0, y1, 0, 0);
    pgpl_ffi::pgmove(xs[0], y0);
    for i in 1..=nn {
        pgpl_ffi::pgdraw(xs[i as usize], y0 + dt * i as f32);
    }
}

/// `PGFUNT(FX,FY,N,TMIN,TMAX,PGFLAG)`：参数方程曲线。
///
/// `PGFLAG == 0` 时原版按弧长做等弧长重采样；本移植采用等价精度
/// 的简化实现：直接以参数取样求范围后 `PGENV` + 连线。
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn pgfunt_(
    fx: *const usize,
    fy: *const usize,
    n: *mut c_int,
    tmin: *mut f32,
    tmax: *mut f32,
    pgflag: *mut c_int,
) {
    let (nn, t0, t1, flag) = unsafe { (*n, *tmin, *tmax, *pgflag) };
    if nn < 1 {
        return;
    }
    let (ax, ay) = (unsafe { fn_ref(fx) }, unsafe { fn_ref(fy) });
    if ax == 0 || ay == 0 {
        return;
    }
    let dt = (t1 - t0) / nn as f32;
    if flag != 0 {
        let (x, y) = unsafe { (call_r1(ax, t0), call_r1(ay, t0)) };
        pgpl_ffi::pgmove(x, y);
        for i in 1..=nn {
            let t = t0 + dt * i as f32;
            let (x, y) = unsafe { (call_r1(ax, t), call_r1(ay, t)) };
            pgpl_ffi::pgdraw(x, y);
        }
        return;
    }
    let nn = nn.min(1000);
    let mut xs = vec![0.0f32; nn as usize + 1];
    let mut ys = vec![0.0f32; nn as usize + 1];
    for (i, (xv, yv)) in xs.iter_mut().zip(ys.iter_mut()).enumerate() {
        let t = t0 + dt * i as f32;
        *xv = unsafe { call_r1(ax, t) };
        *yv = unsafe { call_r1(ay, t) };
    }
    let span = |v: &[f32]| -> (f32, f32) {
        let lo = v.iter().cloned().fold(f32::INFINITY, f32::min);
        let hi = v.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let d = 0.05 * (hi - lo);
        if d == 0.0 {
            (lo - 1.0, hi + 1.0)
        } else {
            (lo - d, hi + d)
        }
    };
    let (xmin, xmax) = span(&xs);
    let (ymin, ymax) = span(&ys);
    pgpl_ffi::pgenv(xmin, xmax, ymin, ymax, 0, 0);
    pgpl_ffi::pgline(nn + 1, xs.as_ptr() as *mut f32, ys.as_ptr() as *mut f32);
}
