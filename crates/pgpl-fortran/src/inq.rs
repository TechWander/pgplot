//! 查询例程的 Fortran ABI 符号（字符串输出按隐藏长度右侧补空格）。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{fput, fsub, fval, mk_cstr};

fsub! {
    /// `PGQNDT(N)`：已注册设备类型数。
    pgqndt_ (n: *mut c_int) => (pgpl_ffi::pgqndt(n));
}

fval! {
    /// `PGQCS(UNITS,XCH,YCH)`：字符尺寸查询。
    pgqcs_ (units: *mut c_int, xch: *mut f32, ych: *mut f32)
        => (pgpl_ffi::pgqcs(*units, xch, ych));
}

/// `PGQINF(ITEM,VALUE,LENGTH)`：VALUE 为定长字符变量，LENGTH 为
/// 输出整型（实际字符数）。容量由隐藏长度 `l_value` 决定——这正是
/// Fortran 版的天然语义（C 版的输入容量参数不存在）。
#[no_mangle]
pub extern "C" fn pgqinf_(
    item: *const c_char,
    value: *mut c_char,
    length: *mut c_int,
    l_item: isize,
    l_value: isize,
) {
    let it = mk_cstr(item, l_item);
    let mut buf = [0 as c_char; 512];
    // 可写容量：变量长度与本地缓冲取小
    let mut n = l_value.clamp(0, 511) as c_int;
    pgpl_ffi::pgqinf(it.as_ptr(), buf.as_mut_ptr(), &mut n);
    let len = n.clamp(0, 511) as usize;
    // SAFETY: buf 为本地缓冲区，n 由 C 层回写（≤511）
    let s = String::from_utf8_lossy(unsafe {
        std::slice::from_raw_parts(buf.as_ptr() as *const u8, len)
    });
    fput(value, l_value, &s);
    // 原版：LENGTH 输出实际字符数（超过变量长度时为变量长度）
    unsafe { *length = len.min(l_value.max(0) as usize) as c_int };
}

/// `PGQDT(N,TYPE,DESCR,INTER)`：两个定长字符串输出；`TYPELEN`/
/// `DESCLen` 在 Fortran 版不存在，长度信息即隐藏串长。
#[no_mangle]
pub extern "C" fn pgqdt_(
    n: *mut c_int,
    typ: *mut c_char,
    descr: *mut c_char,
    inter: *mut c_int,
    l_typ: isize,
    l_descr: isize,
) {
    let mut tb = [0 as c_char; 64];
    let mut tl = l_typ.clamp(0, 63) as c_int;
    let mut db = [0 as c_char; 128];
    let mut dl = l_descr.clamp(0, 127) as c_int;
    pgpl_ffi::pgqdt(
        unsafe { *n },
        tb.as_mut_ptr(),
        &mut tl,
        db.as_mut_ptr(),
        &mut dl,
        inter,
    );
    let (t, d) = (rd(&tb, tl), rd(&db, dl));
    fput(typ, l_typ, &t);
    fput(descr, l_descr, &d);
}

/// 从 C 层回写的 NUL 串缓冲读取字符串（长度指针语义同 `PGQINF`）。
fn rd(buf: &[c_char], len: c_int) -> String {
    let n = (len.clamp(0, buf.len() as c_int - 1)) as usize;
    // SAFETY: buf 为本地缓冲区，n < buf.len()
    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n) })
        .into_owned()
}

/// `PGSAPP(NAME)`（5.3 扩展）：追加设备。
#[no_mangle]
pub extern "C" fn pgapp_(name: *const c_char, len: isize) {
    let n = mk_cstr(name, len);
    pgpl_ffi::pgapp(n.as_ptr());
}
