//! 属性/颜色例程的 Fortran ABI 符号。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{fsub, fval, mk_cstr};

fsub! {
    /// `PGQCI(CI)`。
    pgqci_ (ci: *mut c_int) => (pgpl_ffi::pgqci(ci));
    /// `PGQLW(LW)`。
    pgqlw_ (lw: *mut c_int) => (pgpl_ffi::pgqlw(lw));
    /// `PGQLS(LS)`。
    pgqls_ (ls: *mut c_int) => (pgpl_ffi::pgqls(ls));
    /// `PGQCH(SIZE)`。
    pgqch_ (size: *mut f32) => (pgpl_ffi::pgqch(size));
    /// `PGQCF(FONT)`。
    pgqcf_ (font: *mut c_int) => (pgpl_ffi::pgqcf(font));
    /// `PGQFS(FS)`。
    pgqfs_ (fs: *mut c_int) => (pgpl_ffi::pgqfs(fs));
    /// `PGQHS(ANGLE,SEPN,PHASE)`。
    pgqhs_ (angle: *mut f32, sepn: *mut f32, phase: *mut f32) => (pgpl_ffi::pgqhs(angle,sepn,phase));
    /// `PGQAH(FS,ANGLE,BARB)`。
    pgqah_ (fs: *mut c_int, ang: *mut f32, barb: *mut f32) => (pgpl_ffi::pgqah(fs,ang,barb));
    /// `PGQCIR(LO,HI)`。
    pgqcir_ (lo: *mut c_int, hi: *mut c_int) => (pgpl_ffi::pgqcir(lo,hi));
    /// `PGQTBG(TBCI)`。
    pgqtbg_ (tbci: *mut c_int) => (pgpl_ffi::pgqtbg(tbci));
    /// `PGQCLP(STATE)`。
    pgqclp_ (state: *mut c_int) => (pgpl_ffi::pgqclp(state));
    /// `PGQCOL(CI1,CI2)`。
    pgqcol_ (ci1: *mut c_int, ci2: *mut c_int) => (pgpl_ffi::pgqcol(ci1,ci2));
    /// `PGQITF(ITF)`。
    pgqitf_ (itf: *mut c_int) => (pgpl_ffi::pgqitf(itf));
}

fval! {
    /// 按值标量的属性设置例程。
    pgsci_ (ci: *mut c_int) => (pgpl_ffi::pgsci(*ci));
    pgslw_ (lw: *mut c_int) => (pgpl_ffi::pgslw(*lw));
    pgsls_ (ls: *mut c_int) => (pgpl_ffi::pgsls(*ls));
    pgsch_ (size: *mut f32) => (pgpl_ffi::pgsch(*size));
    pgscf_ (font: *mut c_int) => (pgpl_ffi::pgscf(*font));
    pgsfs_ (fs: *mut c_int) => (pgpl_ffi::pgsfs(*fs));
    pgshs_ (angle: *mut f32, sepn: *mut f32, phase: *mut f32)
        => (pgpl_ffi::pgshs(*angle, *sepn, *phase));
    pgsah_ (fs: *mut c_int, ang: *mut f32, barb: *mut f32)
        => (pgpl_ffi::pgsah(*fs, *ang, *barb));
    pgscir_ (lo: *mut c_int, hi: *mut c_int) => (pgpl_ffi::pgscir(*lo, *hi));
    pgstbg_ (tbci: *mut c_int) => (pgpl_ffi::pgstbg(*tbci));
    pgsclp_ (state: *mut c_int) => (pgpl_ffi::pgsclp(*state));
    pgscr_ (ci: *mut c_int, cr: *mut f32, cg: *mut f32, cb: *mut f32)
        => (pgpl_ffi::pgscr(*ci, *cr, *cg, *cb));
    pgqcr_ (ci: *mut c_int, cr: *mut f32, cg: *mut f32, cb: *mut f32)
        => (pgpl_ffi::pgqcr(*ci, cr, cg, cb));
    pgshls_ (ci: *mut c_int, ch: *mut f32, cl: *mut f32, cs: *mut f32)
        => (pgpl_ffi::pgshls(*ci, *ch, *cl, *cs));
    pgsitf_ (itf: *mut c_int) => (pgpl_ffi::pgsitf(*itf));
    /// `PGCTAB(L,R,G,B,NC,CONTRA,BRIGHT)`：数组原样转发。
    pgctab_ (
        l: *mut f32, r: *mut f32, g: *mut f32, b: *mut f32, nc: *mut c_int,
        contra: *mut f32, bright: *mut f32,
    ) => (pgpl_ffi::pgctab(l, r, g, b, *nc, *contra, *bright));
}

/// `PGSCRN(CI,NAME,IER)`。
#[no_mangle]
pub extern "C" fn pgscrn_(ci: *mut c_int, name: *const c_char, ier: *mut c_int, len: isize) {
    let n = mk_cstr(name, len);
    pgpl_ffi::pgscrn(unsafe { *ci }, n.as_ptr(), ier);
}
