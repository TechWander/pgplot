//! 设备例程的 Fortran ABI 符号（`pgopen_`/`pgclos_`/`pgend_`/…）。
//!
//! `PGOPEN`/`PGBEG` 在 Fortran 中是整数函数：gfortran 用**寄存器**（EAX）
//! 返回结果，实参照引用（`DEV`/`FILE` 为字符实参 → 指针 + 尾随隐藏串长）。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{fsub, fval, mk_cstr};

/// `PGOPEN(DEVICE)`：整数函数，设备号经寄存器返回（<=0 失败）。
///
/// 空串实参（未赋值的 `CHARACTER*N`）按原版惯例回落到 `/XWIN` 语义：
/// 本实现转发空串，由 C 层打开失败返回 0——与原版在无 DISPLAY 时的
/// 行为一致。
#[no_mangle]
pub extern "C" fn pgopen_(dev: *const c_char, len_dev: isize) -> c_int {
    let c = mk_cstr(dev, len_dev);
    pgpl_ffi::pgopen(c.as_ptr())
}

/// `PGBEG(IUNIT,FILE,NXSUB,NYSUB)`：整数函数，寄存器返回设备号。
#[no_mangle]
pub extern "C" fn pgbeg_(
    unit: *mut c_int,
    file: *const c_char,
    nxsub: *mut c_int,
    nysub: *mut c_int,
    len_file: isize,
) -> c_int {
    let c = mk_cstr(file, len_file);
    // SAFETY: 实参均为调用方变量地址
    unsafe { pgpl_ffi::pgbeg(*unit, c.as_ptr(), *nxsub, *nysub) }
}

fsub! {
    /// `PGCLOSE`：关闭当前设备。
    pgclos_ () => (pgpl_ffi::pgclos());
    /// `PGEND`：关闭全部设备。
    pgend_ () => (pgpl_ffi::pgend());
    /// `PGSLCT(ID)`：选择当前设备（C 层标量按值）。
    pgslct_ (id: *mut c_int) => (pgpl_ffi::pgslct(*id));
    /// `PGQID(ID)`：当前设备号（C 层写出参指针）。
    pgqid_ (id: *mut c_int) => (pgpl_ffi::pgqid(id));
    /// `PGPAGE`：前进到下一面板/页。
    pgpage_ () => (pgpl_ffi::pgpage());
    /// `PGERAS`：擦除当前页。
    pgeras_ () => (pgpl_ffi::pgeras());
    /// `PGASK(FLAG)`：面板前进确认开关（C 层标量按值）。
    pgask_ (flag: *mut c_int) => (pgpl_ffi::pgask(*flag));
    /// `PGBBUF`：开始双缓冲。
    pgbbuf_ () => (pgpl_ffi::pgbbuf());
    /// `PGEBUF`：结束双缓冲并提交。
    pgebuf_ () => (pgpl_ffi::pgebuf());
    /// `PGUPDT`：刷新显示。
    pgupdt_ () => (pgpl_ffi::pgupdt());
    /// `PGLDEV`：切换到下一设备（原版：列表输出后关闭）。
    pgldev_ () => (pgpl_ffi::pgldev());
}

fval! {
    /// `PGQASK()`：查询面板前进确认开关（0/1，本移植扩展）。
    pgqask_ () -> c_int => (pgpl_ffi::pgqask());
}
