//! `pgpl-fortran`：PGPLOT 传统 Fortran ABI 绑定层。
//!
//! gfortran 等编译器为无 `BIND(C)` 接口的调用生成如下约定：
//!
//! - 符号名 = 小写例程名 + `_`（`pgopen_`、`pgqinf_`…）；
//! - **全部实参按引用传递**（标量也是地址）；
//! - `CHARACTER` 实参附加隐藏长度实参（**按值** `size_t`），置于实参表
//!   末尾，顺序与字符实参一致；
//! - 返回 `INTEGER`/`LOGICAL`/`REAL` 的函数按 **寄存器**（EAX/XMM0）返回
//!   结果（gfortran 与 C 一致），**不**使用隐藏首结果参数。
//!
//! 本层按该约定导出与原版 `libpgplot.a` 同名的全部符号，转发到
//! `pgpl-ffi`（C ABI 层）：遗留 Fortran 源码无需修改即可直接链接。
//! 函数型例程为 `PGOPEN`/`PGBEG`（EAX 返回设备号）、`PGCURS`/`PGBAND`
//! 等（EAX 返回逻辑值）、`PGNCUR`/`PGOLIN`（EAX 返回点数）与 `PGRND`
//! （XMM0 返回浮点值）。
//!
//! ISO_C_BINDING 显式接口模块见 `fortran/pgplot.f90`（字符隐藏串长
//! 由编译器自动追加，接口不写 `LEN_*`，与本层约定逐参数对应）。
//!
//! # 与 C 层的差异
//!
//! - 字符串：Fortran 为定长、空格补齐、无 NUL。输入串按隐藏长度去尾
//!   空格转成 NUL 串（[`mk_cstr`]）；输出串按隐藏长度右侧补空格
//!   （[`fput`]），不允许泄漏 NUL；
//! - `CH`（`PGCURS`/`PGBAND`）为 `CHARACTER*1` 标量，写 1 字节；
//! - 若某字符实参的 C 转发无需长度（如 `CH`），对应 `_l*` 仅忽略。

// 同 pgpl-ffi：导出函数按 Fortran ABI 解引用调用方指针，
// Rust 无法为 Fortran 侧表达 unsafe 契约，按 FFI 惯例放行。
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{c_char, CString};

pub mod aliases;
pub mod attr;
pub mod device;
pub mod draw;
pub mod env;
pub mod image;
pub mod inq;
pub mod interp;

/// 把 Rust 串写入 Fortran 定长字符变量：右侧补空格，超长截断。
pub(crate) fn fput(p: *mut c_char, len: isize, s: &str) {
    if p.is_null() || len <= 0 {
        return;
    }
    let n = len as usize;
    let bytes = s.as_bytes();
    let k = bytes.len().min(n);
    // SAFETY: 输出缓冲区，调用方（Fortran 运行时）保证 `n` 字节可写
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, p, k);
        for i in k..n {
            *p.add(i) = b' ' as c_char;
        }
    }
}

/// Fortran 定长串（指针 + 隐藏长度）→ NUL 结尾 `CString`（去尾空格）。
pub(crate) fn mk_cstr(p: *const c_char, len: isize) -> CString {
    let s = if p.is_null() || len <= 0 {
        String::new()
    } else {
        // SAFETY: 调用方保证 `p` 指向至少 `len` 字节
        let bytes = unsafe { std::slice::from_raw_parts(p as *const u8, len as usize) };
        let end = bytes.iter().rposition(|&b| b != b' ').map_or(0, |i| i + 1);
        String::from_utf8_lossy(&bytes[..end]).into_owned()
    };
    // 串中若含 NUL（异常输入），截断到第一个 NUL 之前
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// 单字符输出转发用：确保 `CH` 类指针参数非空时可写。
#[allow(dead_code)]
pub(crate) fn one_char(p: *mut c_char) -> u8 {
    if p.is_null() {
        0
    } else {
        // SAFETY: 调用方保证可写 1 字节
        unsafe { *p as u8 }
    }
}

/// 标量透传宏（C 层即指针入参表、无任何字符实参的例程）。
///
/// 全部实参声明为指针并按引用转发；调用写法为块状
/// `name_ (args…) => (pgpl_ffi::name(实参));`：外层括号仅作为
/// 条目分隔锚点（`expr` 会贪婪吞并边界，分隔符必须落在组
/// 内），展开时去掉；无返回值时尾随 `;` 把 `()` 强转为 `()`。
macro_rules! fsub {
    (
        $(
            $(#[$meta:meta])*
            $fname:ident ($($arg:ident: *mut $ty:ty),* $(,)?) $(-> $ret:ty)? =>
            ( $($call:tt)* );
        )*
    ) => {
        $(
            $(#[$meta])*
            #[no_mangle]
            #[allow(clippy::too_many_arguments)]
            pub extern "C" fn $fname($($arg: *mut $ty),*) $(-> $ret)? {
                // SAFETY: 实参均为调用方变量地址（Fortran 引用语义）
                #[allow(unused_unsafe)]
                unsafe { $($call)* }
            }
        )*
    };
}

pub(crate) use fsub;

/// 标量按值转发宏（C 层标量为按值入参的无字符例程）。
///
/// 与 [`fsub!`] 同语法（外层括号仅为分隔锚点）；混合数组/指针
/// 参数时对应实参原样传递（不解引用）。
macro_rules! fval {
    (
        $(
            $(#[$meta:meta])*
            $fname:ident ($($arg:ident: *mut $ty:ty),* $(,)?) $(-> $ret:ty)? =>
            ( $($call:tt)* );
        )*
    ) => {
        $(
            $(#[$meta])*
            #[no_mangle]
            #[allow(clippy::too_many_arguments)]
            pub extern "C" fn $fname($($arg: *mut $ty),*) $(-> $ret)? {
                // SAFETY: 实参均为调用方变量地址（Fortran 引用语义）
                #[allow(unused_unsafe)]
                unsafe { $($call)* }
            }
        )*
    };
}

pub(crate) use fval;
