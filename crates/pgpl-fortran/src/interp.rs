//! 交互例程的 Fortran ABI 符号。
//!
//! gfortran 对标量函数（INTEGER/LOGICAL/REAL）结果一律走**寄存器返回**
//! （与 C 相同），实参照引用 + 字符实参尾随隐藏长度。故：
//!   - `PGCURS`/`PGBAND` 是 LOGICAL 函数：结果在 EAX，`CH` 为 CHARACTER*1
//!     （指针 + 尾随长度 1）；
//!   - `PGNCUR`/`PGOLIN` 是 INTEGER 函数：点数在 EAX 返回；
//!   - `PGLCUR` 是 SUBROUTINE，全部出参照引用。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::fsub;

fsub! {
    /// `PGLCUR(MAXPT,NPT,X,Y)`（C 层即指针出参表，直接透传）。
    pglcur_ (maxpt: *mut c_int, npt: *mut c_int, x: *mut f32, y: *mut f32)
        => (pgpl_ffi::pglcur(*maxpt, npt, x, y));
}

/// `PGCURS(X,Y,CH)`：LOGICAL 函数，结果寄存器返回；CH 尾随隐藏长度。
#[no_mangle]
pub extern "C" fn pgcurs_(x: *mut f32, y: *mut f32, ch: *mut c_char, _len_ch: isize) -> c_int {
    pgpl_ffi::pgcurs(x, y, ch)
}

/// `PGBAND(MODE,POSN,XREF,YREF,X,Y,CH)`：LOGICAL 函数，寄存器返回。
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "C" fn pgband_(
    mode: *mut c_int,
    posn: *mut c_int,
    xref: *mut f32,
    yref: *mut f32,
    x: *mut f32,
    y: *mut f32,
    ch: *mut c_char,
    _len_ch: isize,
) -> c_int {
    // SAFETY: 实参均为调用方变量地址
    unsafe { pgpl_ffi::pgband(*mode, *posn, *xref, *yref, x, y, ch) }
}

/// `PGNCUR(MAXPT,NPT,X,Y,SYMBOL)`：INTEGER 函数，点数寄存器返回。
#[no_mangle]
pub extern "C" fn pgncur_(
    maxpt: *mut c_int,
    npt: *mut c_int,
    x: *mut f32,
    y: *mut f32,
    symbol: *mut c_int,
) -> c_int {
    unsafe { pgpl_ffi::pgncur(*maxpt, npt, x, y, *symbol) }
}

/// `PGOLIN(MAXPT,NPT,X,Y,SYMBOL)`：同上。
#[no_mangle]
pub extern "C" fn pgolin_(
    maxpt: *mut c_int,
    npt: *mut c_int,
    x: *mut f32,
    y: *mut f32,
    symbol: *mut c_int,
) -> c_int {
    unsafe { pgpl_ffi::pgolin(*maxpt, npt, x, y, *symbol) }
}
