//! 查询例程（`pgqinf`/`pgqdt`/`pgqcs`/`pgldev`/…）。
//!
//! 对应原版 `pgqinf.f`/`pgqdt.f`/`pgqndt.f`/`pgqcs.f`/`pgldev.f` 的
//! C 接口。输出字符串的长度参数为 `int *`：输入为缓冲区容量，
//! 返回时更新为实际写入长度（原版 `pgbind` 包装语义）。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{ffi, guard, put_cstr, put_f32, put_i32, sess};

/// 把输出字符串写回 `value/value_length`：容量取 `*length`（缺省 64），
/// 截断并 NUL 结尾，回写实际长度。
fn write_val(value: *mut c_char, length: *mut c_int, s: &str) {
    let cap = if length.is_null() {
        64
    } else {
        // SAFETY: 输出参数指针，调用方保证可读
        unsafe { *length }
    };
    put_cstr(value, cap, s);
    if !length.is_null() {
        // SAFETY: 同上
        unsafe { *length = s.len() as c_int };
    }
}

ffi! {
    /// `PGQINF(ITEM,VALUE,LENGTH)`：查询会话信息。
    ///
    /// `ITEM`（大小写不敏感）：`VERSION`/`STATE`/`USER`/`NOW`/`DEVICE`/
    /// `TYPE`/`VTYPE`/`HARDCOPY`/`TERMINAL`/`CONNECT`/`ERROR`。`LENGTH`
    /// 输入缓冲容量、输出实际长度；容量不足时截断（原版语义）。
    pgqinf / cpgqinf (item: *const c_char, value: *mut c_char, length: *mut c_int) {
        guard(move || {
            let item_s = crate::c_str(item);
            let v = match sess().current() {
                Some(d) => d.qinf(&item_s),
                None => {
                    // 无设备时仅 STATE/VERSION/ERROR 可答（同原版回落）
                    match item_s.to_ascii_uppercase().as_str() {
                        "STATE" => "CLOSED".to_string(),
                        "VERSION" => pgpl_kern::inquire::VERSION.to_string(),
                        _ => String::new(),
                    }
                }
            };
            write_val(value, length, &v);
        })
    }

    /// `PGQDT(N,TYPE,TYPELEN,DESCR,DESCLEN,INTER)`：枚举已注册设备类型。
    ///
    /// `N=0` 查当前设备；`N>0` 查第 `N` 个注册类型。`TYPE`/`DESCR` 为
    /// 输出字符串（长度指针同 `PGQINF` 约定）；`INTER` 输出是否交互
    /// （0/1）。无该类型时仅 `N>0` 分支返回（输出留空，原版语义）。
    pgqdt / cpgqdt (
        n: c_int, typ: *mut c_char, typlen: *mut c_int,
        descr: *mut c_char, desclen: *mut c_int, inter: *mut c_int,
    ) {
        guard(move || {
            pgpl_remote::register_all();
            if n == 0 {
                let s = sess();
                let Some(d) = s.current() else { return };
                write_val(typ, typlen, d.qinf("type").as_str());
                write_val(descr, desclen, "");
                put_i32(inter, if d.caps().interactive { 1 } else { 0 });
            } else if let Some(t) = pgpl_kern::inquire::device_at(n as usize) {
                write_val(typ, typlen, &t.typ);
                write_val(descr, desclen, &t.desc);
                put_i32(inter, if t.hardcopy { 0 } else { 1 });
            }
        })
    }

    /// `PGQNDT(N)`：注册的设备类型个数。
    pgqndt / cpgqndt (n: *mut c_int) {
        guard(move || {
            pgpl_remote::register_all();
            put_i32(n, pgpl_kern::inquire::n_devices() as c_int);
        })
    }

    /// `PGLDEV()`：向标准输出列出全部设备类型（原版行为）。
    pgldev / cpgldev () {
        guard(|| {
            pgpl_remote::register_all();
            let n = pgpl_kern::inquire::n_devices();
            println!("设备类型 ({} 项):", n);
            for i in 1..=n {
                if let Some(t) = pgpl_kern::inquire::device_at(i) {
                    println!("  {:8} {}", t.typ, t.desc);
                }
            }
        })
    }

    /// `PGQCS(UNITS,XCH,YCH)`：查询字符尺寸（单位 0=归一化、1=英寸、
    /// 2=毫米、3=像素）。
    pgqcs / cpgqcs (units: c_int, xch: *mut f32, ych: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (x, y) = d.qcs(units);
                put_f32(xch, x);
                put_f32(ych, y);
            }
        })
    }

    /// `PGAPP(NAME)`：改写当前设备的输出目标（原版 5.3 扩展，保留）。
    pgapp / cpgapp (name: *const c_char) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.app(&crate::c_str(name));
            }
        })
    }
}
