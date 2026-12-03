//! 设备与会话管理（`pgopen`/`pgbeg`/`pgclos`/`pgend`/`pgslct`/…）。
//!
//! 对应原版 `pgopen.f`/`pgbegin.f`/`pgclos.f`/`pgend.f`/`pgslct.f`/
//! `pgpage.f`/`pgeras.f`/`pgask.f`/`pgbbuf.f`/`pgebuf.f` 的 C 接口。

use std::ffi::c_char;
use std::ffi::c_int;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{c_str, ffi, guard, put_i32, sess};

/// `PGASK` 状态（原版为设备无关的全局开关；内核在面板前进时不打断，
/// 该状态仅保留查询语义）。
static ASK: AtomicBool = AtomicBool::new(false);

ffi! {
    /// `PGOPEN(FILE)`：打开图形设备并设为当前。
    ///
    /// 成功返回 1-based 设备号（`GTID`），失败返回 0。规格串与原版一致：
    /// `"file/type"`、`"/PNG"`、`"localhost:7777/RMT"`、无类型时按扩展名
    /// 推断。
    pgopen / cpgopen (file: *const c_char) -> c_int {
        guard(move || {
            pgpl_remote::register_all();
            let spec = c_str(file);
            match pgpl_remote::open_spec(&spec) {
                Ok(drv) => sess().add(drv).map(|i| i as c_int).unwrap_or(0),
                Err(_) => 0,
            }
        })
    }

    /// `PGBBUF`：开始缓冲图元（`PGUPDT`/`PGEBUF` 提交）。
    pgbbuf / cpgbbuf () {
        guard(|| {
            if let Some(d) = sess().current_mut() {
                d.buffer_on();
            }
        })
    }

    /// `PGEBUF`：结束缓冲并提交。
    pgebuf / cpgebuf () {
        guard(|| {
            if let Some(d) = sess().current_mut() {
                d.buffer_off();
            }
        })
    }

    /// `PGBEG(UNIT,FILE,NXSUB,NYSUB)`：打开设备并细分面板；成功返回 1。
    ///
    /// `UNIT` 仅保留原版签名（Fortran 通道号，本实现忽略）。
    pgbeg / cpgbeg (unit: c_int, file: *const c_char, nxsub: c_int, nysub: c_int) -> c_int {
        guard(move || {
            let _ = unit;
            let id = pgopen(file);
            if id == 0 {
                return 0;
            }
            if let Some(d) = sess().current_mut() {
                d.subp(nxsub, nysub);
            }
            1
        })
    }

    /// `PGCLOS`：关闭当前设备。
    pgclos / cpgclos () {
        guard(|| sess().close_current())
    }

    /// `PGEND`：关闭全部设备并结束绘图。
    pgend / cpgend () {
        guard(|| sess().close_all())
    }

    /// `PGSLCT(ID)`：选择当前设备（`PGQID` 返回值的范围）。
    pgslct / cpgslct (id: c_int) {
        guard(move || {
            sess().slct(id.max(0) as usize);
        })
    }

    /// `PGQID(ID)`：当前设备号（无设备写 0）。
    pgqid / cpgqid (id: *mut c_int) {
        guard(move || {
            put_i32(id, sess().current_id() as c_int);
        })
    }

    /// `PGPAGE`：面板前进，绕回时换新页（原版 `pgpage.f` 语义）。
    pgpage / cpgpage () {
        guard(|| {
            if let Some(d) = sess().current_mut() {
                d.advance();
            }
        })
    }

    /// `PGERAS`：擦除当前页（重置为背景色）。
    pgeras / cpgeras () {
        guard(|| {
            if let Some(d) = sess().current_mut() {
                let _ = d.erase();
            }
        })
    }

    /// `PGASK(FLAG)`：设置面板前进确认开关（`Logical`，即 `int`）。
    pgask / cpgask (flag: c_int) {
        ASK.store(flag != 0, Ordering::SeqCst);
    }

    /// `PGQASK()`：查询面板前进确认开关（0/1）。
    ///
    /// 原版 C 接口无此例程（Fortran 扩展），保留以便移植。
    pgqask / cpgqask () -> c_int {
        ASK.load(Ordering::SeqCst) as c_int
    }

    /// `PGUPDT`：提交缓冲图元并刷新显示。
    pgupdt / cpgupdt () {
        guard(|| {
            if let Some(d) = sess().current_mut() {
                let _ = d.update();
            }
        })
    }
}
