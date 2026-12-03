//! 交互例程（`pgcurs`/`pgband`/`pgncur`/`pgolin`）。
//!
//! 阻塞等待展示端事件（本地窗口 `XRS`、远程 `RMT`）。设备不支持交互
//! 或连接断开时：`pgcurs`/`pgband` 返回 0 且 `CH='\0'`、`pgncur`/
//! `pgolin` 返回收到的点数——与原版 `PGBAND < 1` 的失败语义一致。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{f32s, ffi, guard, put_f32, sess};

/// 把 `(f64, f64, char)` 写回 C 输出参数（`CH` 为单字符标量指针）。
fn emit(x: *mut f32, y: *mut f32, ch: *mut c_char, wx: f64, wy: f64, c: char) -> c_int {
    put_f32(x, wx as f32);
    put_f32(y, wy as f32);
    if !ch.is_null() {
        let b = if c == '\0' {
            0u8
        } else if c.is_ascii() {
            c as u8
        } else {
            0
        };
        // SAFETY: 调用方保证 `ch` 至少 1 字节可写（原版约定单标量）
        unsafe { *ch = b as c_char };
    }
    1
}

ffi! {
    /// `PGCURS(X,Y,CH)`：读一个游标位置；`X`/`Y` 为世界坐标输入输出。
    pgcurs / cpgcurs (x: *mut f32, y: *mut f32, ch: *mut c_char) -> c_int {
        guard(|| {
            let mut s = sess();
            let Some(d) = s.current_mut() else { return 0 };
            match d.cursor() {
                Some((wx, wy, c)) => emit(x, y, ch, wx, wy, c),
                None => 0,
            }
        })
    }

    /// `PGBAND(MODE,POSN,XREF,YREF,X,Y,CH)`：带锚点/模式线的游标读取。
    ///
    /// `MODE` 为 0..7（0 等价 `PGCURS`，1 锚点线段，2 矩形，3/4 十字线，
    /// 5/6 单线，7 十字叉）；`POSN=1` 时把光标置于 `(X,Y)`。
    pgband / cpgband (
        mode: c_int, posn: c_int, xref: f32, yref: f32,
        x: *mut f32, y: *mut f32, ch: *mut c_char,
    ) -> c_int {
        guard(move || {
            let mut s = sess();
            let Some(d) = s.current_mut() else { return 0 };
            match d.band(mode, posn, xref as f64, yref as f64) {
                Some(h) => emit(x, y, ch, h.x, h.y, h.ch),
                None => 0,
            }
        })
    }

    /// `PGLCUR(MAXPT,NPT,X,Y)`：游标输入折线（`A` 加点、`D` 撤销、`X`
    /// 退出）。`NPT` 输入输出，同 `PGOLIN`。
    pglcur / cpglcur (maxpt: c_int, npt: *mut c_int, x: *mut f32, y: *mut f32) {
        guard(|| {
            let mut s = sess();
            let Some(d) = s.current_mut() else { return };
            let n0 = if npt.is_null() { 0 } else { unsafe { *npt } };
            let mut pts: Vec<(f64, f64)> = f32s(x as *const f32, n0)
                .iter()
                .zip(f32s(y as *const f32, n0))
                .map(|(a, b)| (*a as f64, *b as f64))
                .collect();
            d.lcur(maxpt.max(0) as usize, &mut pts);
            write_back(x, y, npt, &pts);
        })
    }

    /// `PGNCUR(MAXPT,NPT,X,Y,SYMBOL)`：游标输入点集（按 x 排序）。
    ///
    /// `NPT` 为输入输出：进入时是初始点数，退出时是实际点数。
    pgncur / cpgncur (maxpt: c_int, npt: *mut c_int, x: *mut f32, y: *mut f32, symbol: c_int) -> c_int {
        guard(|| {
            let mut s = sess();
            let Some(d) = s.current_mut() else { return 0 };
            let n0 = if npt.is_null() { 0 } else { unsafe { *npt } };
            let mut pts: Vec<(f64, f64)> = f32s(x as *const f32, n0)
                .iter()
                .zip(f32s(y as *const f32, n0))
                .map(|(a, b)| (*a as f64, *b as f64))
                .collect();
            d.ncur(maxpt.max(0) as usize, &mut pts, symbol);
            write_back(x, y, npt, &pts);
            pts.len() as c_int
        })
    }

    /// `PGOLIN(MAXPT,NPT,X,Y,SYMBOL)`：游标输入点集（保持输入顺序）。
    pgolin / cpgolin (maxpt: c_int, npt: *mut c_int, x: *mut f32, y: *mut f32, symbol: c_int) -> c_int {
        guard(|| {
            let mut s = sess();
            let Some(d) = s.current_mut() else { return 0 };
            let n0 = if npt.is_null() { 0 } else { unsafe { *npt } };
            let mut pts: Vec<(f64, f64)> = f32s(x as *const f32, n0)
                .iter()
                .zip(f32s(y as *const f32, n0))
                .map(|(a, b)| (*a as f64, *b as f64))
                .collect();
            d.olin(maxpt.max(0) as usize, &mut pts, symbol);
            write_back(x, y, npt, &pts);
            pts.len() as c_int
        })
    }
}

/// 把点集写回 C 数组（容量以 `maxpt` 为上限由调用方保证）。
fn write_back(x: *mut f32, y: *mut f32, npt: *mut c_int, pts: &[(f64, f64)]) {
    if x.is_null() || y.is_null() || npt.is_null() {
        return;
    }
    // SAFETY: 调用方保证缓冲区可容纳 `maxpt` 个点（原版约定）
    unsafe {
        for (i, (px, py)) in pts.iter().enumerate() {
            *x.add(i) = *px as f32;
            *y.add(i) = *py as f32;
        }
        *npt = pts.len() as c_int;
    }
}
