//! FFI 绘图功能广度集成测试：通过 `pgpl-ffi` 导出的 C ABI 例程，
//! 端到端跑一遍等值线 / 图像 / 矢量场 / 多边形 / 颜色表 / 直方图 /
//! 视口面板等主要绘图功能，落地 PNG 并校验非空白。
//!
//! 会话为进程级全局状态，故用互斥锁串行化（同一测试二进制内并行线程
//! 会互相踩踏）。
use std::ffi::{c_char, c_int, CString};
use std::sync::{Mutex, MutexGuard};

use pgpl_ffi::{
    cpgbin, cpgcirc, cpgcons, cpgctab, cpggray, cpghist, cpgpani, cpgpixl, cpgpoly, cpgqcr,
    cpgrect, cpgscr, cpgsubp, cpgswin, cpgvect,
};

fn lock() -> MutexGuard<'static, ()> {
    static M: Mutex<()> = Mutex::new(());
    // 毒化可恢复（本文件测试不 panic 持有锁的路径）。
    M.lock().unwrap_or_else(|e| e.into_inner())
}

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

/// 把数据网格填成平滑函数，供等值线 / 图像使用。
fn synth(a: &mut [f32], n: usize) {
    for j in 0..n {
        for i in 0..n {
            let x = i as f32 / n as f32;
            let y = j as f32 / n as f32;
            a[j * n + i] = (6.0 * x).sin() * (6.0 * y).cos();
        }
    }
}

#[test]
fn ffi_plot_features() {
    let _g = lock();
    let path = format!("/tmp/pgpl_features_{}.png", std::process::id());
    let spec = c(&format!("{path}/PNG"));
    let id = pgpl_ffi::pgopen(spec.as_ptr());
    assert!(id >= 1, "pgopen 失败: {id}");

    let n = 32usize;
    let nn = n * n;
    let mut a = vec![0.0f32; nn];
    synth(&mut a, n);
    let tr: [f32; 6] = [0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    let levels: [f32; 5] = [-0.8, -0.4, 0.0, 0.4, 0.8];

    // 面板 1：等值线 + 灰度图像。
    pgpl_ffi::cpgsvp(0.08, 0.48, 0.55, 0.92);
    pgpl_ffi::cpgwnad(0.0, 1.0, 0.0, 1.0);
    pgpl_ffi::cpgenv(0.0, 1.0, 0.0, 1.0, 0, 0);
    cpggray(
        a.as_ptr(),
        n as c_int,
        n as c_int,
        1,
        n as c_int,
        1,
        n as c_int,
        1.0,
        0.0,
        tr.as_ptr(),
    );
    cpgcons(
        a.as_ptr(),
        n as c_int,
        n as c_int,
        1,
        n as c_int,
        1,
        n as c_int,
        levels.as_ptr(),
        levels.len() as c_int,
        tr.as_ptr(),
    );

    // 面板 2：矢量场。
    let mut b = vec![0.0f32; nn];
    for (k, v) in b.iter_mut().enumerate() {
        *v = ((k % n) as f32 - n as f32 / 2.0) * 0.05;
    }
    pgpl_ffi::cpgsvp(0.55, 0.95, 0.55, 0.92);
    pgpl_ffi::cpgenv(0.0, 1.0, 0.0, 1.0, 0, 0);
    cpgvect(
        a.as_ptr(),
        b.as_ptr(),
        n as c_int,
        n as c_int,
        1,
        n as c_int,
        1,
        n as c_int,
        0.5,
        10,
        tr.as_ptr(),
        0.0,
    );

    // 面板 3：像素图 + 多边形/圆/矩形。
    let mut ia = vec![0i32; nn];
    for (k, v) in ia.iter_mut().enumerate() {
        *v = 1 + (k % 200) as c_int;
    }
    pgpl_ffi::cpgsvp(0.08, 0.48, 0.08, 0.45);
    pgpl_ffi::cpgenv(0.0, 1.0, 0.0, 1.0, 0, 0);
    cpgpixl(
        ia.as_ptr(),
        n as c_int,
        n as c_int,
        1,
        n as c_int,
        1,
        n as c_int,
        0.0,
        1.0,
        0.0,
        1.0,
    );
    let px = [0.2f32, 0.8, 0.5];
    let py = [0.2f32, 0.3, 0.8];
    cpgpoly(3, px.as_ptr(), py.as_ptr());
    cpgcirc(0.5, 0.5, 0.15);
    cpgrect(0.1, 0.4, 0.6, 0.9);

    // 面板 4：直方图 + 分箱。
    pgpl_ffi::cpgsvp(0.55, 0.95, 0.08, 0.45);
    let data: Vec<f32> = (0..200).map(|i| ((i as f32) * 0.1).sin()).collect();
    cpgbin(data.len() as c_int, std::ptr::null(), data.as_ptr(), 1);
    pgpl_ffi::cpgenv(-1.0, 1.0, 0.0, 60.0, 0, 0);
    cpgbin(data.len() as c_int, std::ptr::null(), data.as_ptr(), 1);
    cpghist(data.len() as c_int, data.as_ptr(), -1.0, 1.0, 20, 0);

    // 颜色表 / 自定义颜色往返。
    let ll = [0.0f32, 0.5, 1.0];
    let lr = [0.0f32, 1.0, 1.0];
    let lg = [0.0f32, 0.0, 1.0];
    let lb = [0.0f32, 0.0, 0.0];
    cpgctab(
        ll.as_ptr(),
        lr.as_ptr(),
        lg.as_ptr(),
        lb.as_ptr(),
        3,
        1.0,
        0.0,
    );
    cpgscr(6, 0.5, 0.25, 0.75);
    let mut r = 0.0f32;
    let mut g = 0.0f32;
    let mut bl = 0.0f32;
    cpgqcr(6, &mut r, &mut g, &mut bl);
    // PNG 调色板为 8 位量化，往返误差上界 ~1/255。
    assert!(
        (r - 0.5).abs() < 0.004 && (g - 0.25).abs() < 0.004 && (bl - 0.75).abs() < 0.004,
        "cpgscr/cpgqcr 往返不一致: {r},{g},{bl}"
    );

    // 视口 / 面板布局查询不崩溃；子面板切换。
    cpgsubp(2, 2);
    cpgpani(1, 1);
    cpgswin(0.0, 1.0, 0.0, 1.0);

    pgpl_ffi::pgclos();

    let bytes = std::fs::read(&path).expect("缺少功能测试 PNG");
    assert!(bytes.len() > 1500, "PNG 过小: {}", bytes.len());
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let _ = std::fs::remove_file(&path);
}

// 保证 c_char 未被优化掉（部分签名会用到）。
#[allow(dead_code)]
fn _type_anchor(_: *const c_char) {}
