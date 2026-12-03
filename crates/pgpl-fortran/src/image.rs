//! 图像/等值线例程的 Fortran ABI 符号（全部为子程序、无字符实参，
//! 除 `PGCONL`/`PGWEDG`）。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{fval, mk_cstr};

fval! {
    /// `PGCONS(A,IDIM,JDIM,I1,I2,J1,J2,C,NC,TR)`：`TR` 为 `REAL*4[6]`。
    pgcons_ (
        a: *mut f32, idim: *mut c_int, jdim: *mut c_int, i1: *mut c_int,
        i2: *mut c_int, j1: *mut c_int, j2: *mut c_int, c: *mut f32,
        nc: *mut c_int, tr: *mut f32,
    ) => (pgpl_ffi::pgcons(a, *idim, *jdim, *i1, *i2, *j1, *j2, c, *nc, tr));
    /// `PGCONB(...,BLANK)`。
    pgconb_ (
        a: *mut f32, idim: *mut c_int, jdim: *mut c_int, i1: *mut c_int,
        i2: *mut c_int, j1: *mut c_int, j2: *mut c_int, c: *mut f32,
        nc: *mut c_int, tr: *mut f32, blank: *mut f32,
    ) => (pgpl_ffi::pgconb(a, *idim, *jdim, *i1, *i2, *j1, *j2, c, *nc, tr, *blank));
    /// `PGCONF(...,C1,C2,TR)`。
    pgconf_ (
        a: *mut f32, idim: *mut c_int, jdim: *mut c_int, i1: *mut c_int,
        i2: *mut c_int, j1: *mut c_int, j2: *mut c_int, c1: *mut f32,
        c2: *mut f32, tr: *mut f32,
    ) => (pgpl_ffi::pgconf(a, *idim, *jdim, *i1, *i2, *j1, *j2, *c1, *c2, tr));
    /// `PGCONT(...)`。
    pgcont_ (
        a: *mut f32, idim: *mut c_int, jdim: *mut c_int, i1: *mut c_int,
        i2: *mut c_int, j1: *mut c_int, j2: *mut c_int, c: *mut f32,
        nc: *mut c_int, tr: *mut f32,
    ) => (pgpl_ffi::pgcont(a, *idim, *jdim, *i1, *i2, *j1, *j2, c, *nc, tr));
    /// `PGVECT(A,B,...,C,NC,TR,BLANK)`。
    pgvect_ (
        a: *mut f32, b: *mut f32, idim: *mut c_int, jdim: *mut c_int,
        i1: *mut c_int, i2: *mut c_int, j1: *mut c_int, j2: *mut c_int,
        c: *mut f32, nc: *mut c_int, tr: *mut f32, blank: *mut f32,
    ) => (pgpl_ffi::pgvect(a, b, *idim, *jdim, *i1, *i2, *j1, *j2, *c, *nc, tr, *blank));
    /// `PGIMAG(...,A1,A2,TR)`。
    pgimag_ (
        a: *mut f32, idim: *mut c_int, jdim: *mut c_int, i1: *mut c_int,
        i2: *mut c_int, j1: *mut c_int, j2: *mut c_int, a1: *mut f32,
        a2: *mut f32, tr: *mut f32,
    ) => (pgpl_ffi::pgimag(a, *idim, *jdim, *i1, *i2, *j1, *j2, *a1, *a2, tr));
    /// `PGGRAY(...,FG,BG,TR)`。
    pggray_ (
        a: *mut f32, idim: *mut c_int, jdim: *mut c_int, i1: *mut c_int,
        i2: *mut c_int, j1: *mut c_int, j2: *mut c_int, fg: *mut f32,
        bg: *mut f32, tr: *mut f32,
    ) => (pgpl_ffi::pggray(a, *idim, *jdim, *i1, *i2, *j1, *j2, *fg, *bg, tr));
    /// `PGPIXL(IA,...,X1,X2,Y1,Y2)`：`IA` 为 `INTEGER*4` 数组。
    pgpixl_ (
        ia: *mut c_int, idim: *mut c_int, jdim: *mut c_int, i1: *mut c_int,
        i2: *mut c_int, j1: *mut c_int, j2: *mut c_int, x1: *mut f32,
        x2: *mut f32, y1: *mut f32, y2: *mut f32,
    ) => (pgpl_ffi::pgpixl(ia, *idim, *jdim, *i1, *i2, *j1, *j2, *x1, *x2, *y1, *y2));
    /// `PGHI2D(DATA,NXV,NYV,IX1,IX2,IY1,IY2,X,IOFF,BIAS,CENTER,YLIMS)`。
    pghi2d_ (
        data: *mut f32, nxv: *mut c_int, nyv: *mut c_int, ix1: *mut c_int,
        ix2: *mut c_int, iy1: *mut c_int, iy2: *mut c_int, x: *mut f32,
        ioff: *mut c_int, bias: *mut f32, center: *mut c_int, ylims: *mut f32,
    ) => (pgpl_ffi::pghi2d(data, *nxv, *nyv, *ix1, *ix2, *iy1, *iy2, x, *ioff,
        *bias, *center, ylims));
}

/// `PGCONL(A,...,C,TR,LABEL,INTVAL,MININT)`。
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn pgconl_(
    a: *mut f32,
    idim: *mut c_int,
    jdim: *mut c_int,
    i1: *mut c_int,
    i2: *mut c_int,
    j1: *mut c_int,
    j2: *mut c_int,
    c: *mut f32,
    tr: *mut f32,
    label: *const c_char,
    intval: *mut c_int,
    minint: *mut c_int,
    len: isize,
) {
    let l = mk_cstr(label, len);
    unsafe {
        pgpl_ffi::pgconl(
            a,
            *idim,
            *jdim,
            *i1,
            *i2,
            *j1,
            *j2,
            *c,
            tr,
            l.as_ptr(),
            *intval,
            *minint,
        );
    }
}

/// `PGWEDG(SIDE,DISP,WIDTH,FG,BG,LABEL)`。
#[no_mangle]
pub extern "C" fn pgwedg_(
    side: *const c_char,
    disp: *mut f32,
    width: *mut f32,
    fg: *mut f32,
    bg: *mut f32,
    label: *const c_char,
    l1: isize,
    l2: isize,
) {
    let (s, t) = (mk_cstr(side, l1), mk_cstr(label, l2));
    unsafe {
        pgpl_ffi::pgwedg(s.as_ptr(), *disp, *width, *fg, *bg, t.as_ptr());
    }
}
