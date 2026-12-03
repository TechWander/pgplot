//! `pgpl-ffi`：PGPLOT C ABI 兼容层。
//!
//! 导出与原版 `libcpgplot` **同名同签名**的 C 符号：每个例程导出两个
//! 名字——`pgopen`（Fortran 风格名）与 `cpgopen`（原版 C 包装名），共享
//! 同一实现。签名约定与原版 `cpgplot.h`（`pgbind` 生成）完全一致：
//!
//! - 输入标量按值（`int`/`float`），数组为 `const T *`；
//! - 输出参数为 `T *` 指针（可传 NULL 忽略）；
//! - 字符串为 NUL 结尾 `char *`；
//! - `Logical` 即 `int`；
//! - `pgopen` 成功返回 1-based 设备号，失败返回 0。
//!
//! C/C++ 程序只需把链接目标换成 `libpgplot.so`（或 `cpgplot.h` 指向本
//! 头文件）即可原样工作。Fortran 侧的 `pgopen_`（带下划线后缀、全引用
//! 传参）由 `pgpl-fortran`（t8）在本层之上转发。
//!
//! # 全局状态
//!
//! 原版 PGPLOT 是全局单例语义：所有 `PG*` 例程作用于"当前设备"。
//! 本层用一把全局 `Mutex<Session>` 复刻：`pgopen` 打开设备并隐式选择，
//! `pgslct` 切换。加锁仅为避免数据竞争，串行化语义与单线程程序一致。
//!
//! # ABI 约定
//!
//! - 坐标一律 `f32`（Fortran `REAL*4`）；内核世界坐标内部用 `f64`，
//!   边界处转换；
//! - 导出函数不得 unwind：全部经 [`guard`] 捕获 panic，失败时对 `void`
//!   函数静默、对返回值函数回退错误码，保护宿主进程。
//!
//! # 交互例程
//!
//! `pgband`/`pgcurs`/`pgncur`/`pgolin` 阻塞等待展示端事件（窗口或
//! 远程 viewer），连接断开时与原版一致返回 `ch='\0'` / `n=0`。

// C ABI 导出函数按原版约定解引用调用方传入的指针；Rust 的 `unsafe fn`
// 无法为 C 侧调用方表达这一契约（C 头文件不标注），按 FFI 惯例放行。
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::{c_char, c_int, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{LazyLock, Mutex, MutexGuard};

use pgpl_kern::session::Session;

pub mod attr;
pub mod device;
pub mod draw;
pub mod env;
pub mod image;
pub mod inq;
pub mod interp;

// 扁平化再导出：Rust 侧（rlib 消费者、集成测试、Fortran 绑定）可直接
// 以 `pgpl_ffi::pgopen(..)` 调用；C 侧按链接符号使用，不受影响。
pub use attr::*;
pub use device::*;
pub use draw::*;
pub use env::*;
pub use image::*;
pub use inq::*;
pub use interp::*;

/// 双名导出宏。
///
/// `$name` 为 Fortran 风格名（`pgline`），`$cname` 为原版 libcpgplot
/// 的 C 包装名（`cpgline`）；两者同签名、共享 `$body` 实现。文档与
/// 属性（如 `#[allow(clippy::too_many_arguments)]`）同时作用于两个
/// 导出。
macro_rules! ffi {
    ($(
        $(#[$meta:meta])*
        $name:ident / $cname:ident ($($arg:ident: $ty:ty),* $(,)?) $(-> $ret:ty)? $body:block
    )*) => {
        $(
            $(#[$meta])*
            #[no_mangle]
            pub extern "C" fn $name($($arg: $ty),*) $(-> $ret)? $body
        )*
        $(
            $(#[$meta])*
            #[no_mangle]
            pub extern "C" fn $cname($($arg: $ty),*) $(-> $ret)? {
                $name($($arg),*)
            }
        )*
    };
}

pub(crate) use ffi;

/// 全局会话（当前设备语义的载体）。
static SESSION: LazyLock<Mutex<Session>> = LazyLock::new(|| Mutex::new(Session::new()));

/// 锁住全局会话（poisoned 时取回内部数据——绘图状态仍可用）。
pub(crate) fn sess() -> MutexGuard<'static, Session> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

/// FFI 边界的 panic 防护：捕获 unwind，返回 `Ok` 值或 `fallback`。
pub(crate) fn guard<T: Default>(f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_default()
}

/// 读取 NUL 结尾 C 字符串；空指针/非法 UTF-8 回落空串。
/// 原版对不可见字符的处理由内核完成，这里只保证不 panic。
pub(crate) fn c_str(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: 调用方（C ABI）保证 `p` 指向 NUL 结尾字符串或为空
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// 把 `n` 元素 `f32` 数组指针借成切片；空指针或非正长度得空切片。
pub(crate) fn f32s<'a>(p: *const f32, n: c_int) -> &'a [f32] {
    if p.is_null() || n <= 0 {
        return &[];
    }
    // SAFETY: 调用方保证 `p` 指向至少 `n` 个 `f32`
    unsafe { std::slice::from_raw_parts(p, n as usize) }
}

/// `i32` 数组指针借成切片。
pub(crate) fn i32s<'a>(p: *const c_int, n: c_int) -> &'a [i32] {
    if p.is_null() || n <= 0 {
        return &[];
    }
    // SAFETY: 调用方保证 `p` 指向至少 `n` 个 `i32`
    unsafe { std::slice::from_raw_parts(p, n as usize) }
}

/// `f32` 数组 → `f64` 向量（世界坐标边界转换）。
pub(crate) fn f32_to_f64(p: *const f32, n: c_int) -> Vec<f64> {
    f32s(p, n).iter().map(|v| *v as f64).collect()
}

/// 读取 C 的 `TR`（6 元素变换矩阵，`f32`）为内核的 `[f64; 6]`；
/// 空指针得全零矩阵。
pub(crate) fn tr6(p: *const f32) -> [f64; 6] {
    let mut a = [0.0f64; 6];
    for (i, v) in f32s(p, 6).iter().enumerate() {
        a[i] = *v as f64;
    }
    a
}

/// 输出参数写入（空指针忽略——与原版"不需要就传 NULL"习惯兼容）。
pub(crate) fn put_f32(p: *mut f32, v: f32) {
    if !p.is_null() {
        // SAFETY: 输出参数，调用方保证可写
        unsafe { *p = v };
    }
}

pub(crate) fn put_i32(p: *mut c_int, v: c_int) {
    if !p.is_null() {
        // SAFETY: 输出参数，调用方保证可写
        unsafe { *p = v };
    }
}

/// 写出 C 字符串（截断到 `len-1` 并 NUL 结尾；`len<=1` 或空指针忽略）。
pub(crate) fn put_cstr(p: *mut c_char, len: c_int, s: &str) {
    if p.is_null() || len <= 1 {
        return;
    }
    let bytes = s.as_bytes();
    let n = bytes.len().min(len as usize - 1);
    // SAFETY: 输出缓冲区，调用方保证至少 `len` 字节可写
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr() as *const c_char, p, n);
        *p.add(n) = 0;
    }
}
