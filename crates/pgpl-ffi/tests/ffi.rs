//! FFI 层集成测试：通过 C ABI 入口走完整绘图链。
//!
//! 覆盖两类场景：
//!   1. 会话级全链：`pgopen` PNG → `pgenv`/`pgline`/`pgpt`/`pgptxt` →
//!      `pgqinf` 查询 → `pgclos`，断言 PNG 文件真实落地且签名合法；
//!   2. 纯计算例程：`pgrnd`/`pgrnge`/`pgnumb`/`pgqndt`（无需设备）。
//!
//! 注意：FFI 层持有全局会话（`static SESSION`），涉及会话的断言必须
//! 收在同一个 `#[test]` 内并用本地锁串行化，避免并行测试互串。

use std::ffi::{CStr, CString};
use std::os::raw::c_int;
use std::sync::Mutex;

static SESSION_LOCK: Mutex<()> = Mutex::new(());

/// 串行化所有涉及全局会话的测试（中毒可恢复：前置 panic 不应级联）。
fn session_lock() -> std::sync::MutexGuard<'static, ()> {
    SESSION_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

/// 读取 C 输出字符串（固定容量缓冲）。
fn cstr(buf: &[std::os::raw::c_char]) -> String {
    // SAFETY: 缓冲区由被测例程写入并以 NUL 结尾
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

/// 构造零初始化的 C 字符缓冲。
fn cbuf(n: usize) -> Vec<std::os::raw::c_char> {
    vec![0; n]
}

// ---------------------------------------------------------------- 会话全链

#[test]
fn ffi_png_pipeline() {
    let _guard = session_lock();

    let path = format!("/tmp/pgpl_ffi_test_{}.png", std::process::id());
    let _ = std::fs::remove_file(&path);

    // 打开 PNG 设备
    let spec = c(&format!("{path}/PNG"));
    let id = pgpl_ffi::pgopen(spec.as_ptr());
    assert!(id >= 1, "pgopen 应返回 1-based 设备号, got {id}");

    let mut qid = 0;
    pgpl_ffi::pgqid(&mut qid);
    assert_eq!(qid, id, "pgqid 应与 pgopen 返回值一致");

    // 坐标轴 + 曲线 + 散点 + 文本
    let xl = c("x");
    let yl = c("sin x");
    let tl = c("pgplot-rs FFI");
    pgpl_ffi::pglab(xl.as_ptr(), yl.as_ptr(), tl.as_ptr());
    let (zero, two_pi) = (0.0f32, std::f32::consts::PI * 2.0);
    pgpl_ffi::pgenv(zero, two_pi, -1.2, 1.2, 0, 0);

    let n = 100usize;
    let xs: Vec<f32> = (0..n).map(|i| two_pi * i as f32 / (n - 1) as f32).collect();
    let ys: Vec<f32> = xs.iter().map(|x| x.sin()).collect();
    pgpl_ffi::pgline(n as c_int, xs.as_ptr(), ys.as_ptr());

    let px = [0.5f32, 1.5, 3.0];
    let py = [0.5f32, 0.99, 0.14];
    pgpl_ffi::pgpt(3, px.as_ptr(), py.as_ptr(), 1);

    // 属性与绘图穿插（覆盖 attr 通道的无设备依赖路径）
    pgpl_ffi::pgslw(3);
    pgpl_ffi::pgsci(2);
    let txt = c("FFI #1");
    pgpl_ffi::pgtext(4.0, 0.6, txt.as_ptr());
    let ang = 0.0f32;
    pgpl_ffi::pgptxt(5.0, 0.4, ang, 0.5, txt.as_ptr());
    pgpl_ffi::pgslw(1);
    pgpl_ffi::pgsci(1);

    // 设备信息查询
    let mut vbuf = cbuf(64);
    let mut vlen: c_int = 64;
    let item = c("TYPE");
    pgpl_ffi::pgqinf(item.as_ptr(), vbuf.as_mut_ptr(), &mut vlen);
    assert_eq!(cstr(&vbuf), "PNG", "PGQINF TYPE");
    assert_eq!(vlen, 3, "PGQINF 应回写实际长度");

    let item = c("HARDCOPY");
    vlen = 64;
    let mut vbuf2 = cbuf(64);
    pgpl_ffi::pgqinf(item.as_ptr(), vbuf2.as_mut_ptr(), &mut vlen);
    assert_eq!(cstr(&vbuf2), "YES", "PGQINF HARDCOPY");

    // 关闭设备 → PNG 落盘
    pgpl_ffi::pgclos();
    let mut qid = -1;
    pgpl_ffi::pgqid(&mut qid);
    assert_eq!(qid, 0, "关闭后 pgqid 应为 0");

    let item = c("STATE");
    let mut vbuf = cbuf(64);
    let mut vlen: c_int = 64;
    pgpl_ffi::pgqinf(item.as_ptr(), vbuf.as_mut_ptr(), &mut vlen);
    assert_eq!(cstr(&vbuf), "CLOSED", "关闭后 STATE 应为 CLOSED");

    let bytes = std::fs::read(&path).expect("PNG 文件应已生成");
    std::fs::remove_file(&path).ok();
    assert!(bytes.len() > 100, "PNG 尺寸异常: {}", bytes.len());
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG 签名");
}

#[test]
fn ffi_device_catalog() {
    let _guard = session_lock();

    // 设备表枚举（pgqdt 内部会确保 register_all 已执行）
    let mut n = 0;
    pgpl_ffi::pgqndt(&mut n);
    assert!(n >= 4, "至少应注册 PNG/PPM/PS/SVG/XRS/RMT, got {n}");

    let mut typ = cbuf(16);
    let mut tlen: c_int = 16;
    let mut descr = cbuf(80);
    let mut dlen: c_int = 80;
    let mut inter = -1;
    pgpl_ffi::pgqdt(
        1,
        typ.as_mut_ptr(),
        &mut tlen,
        descr.as_mut_ptr(),
        &mut dlen,
        &mut inter,
    );
    assert_eq!(cstr(&typ), "PNG", "第 1 个注册类型应为 PNG");
    assert_eq!(inter, 0, "PNG 非交互式");

    // pgbeg 打开 / pgend 全关
    let path = format!("/tmp/pgpl_ffi_test_beg_{}.ppm", std::process::id());
    let spec = c(&format!("{path}/PPM"));
    let rc = pgpl_ffi::pgbeg(0, spec.as_ptr(), 2, 2);
    assert_eq!(rc, 1, "pgbeg 成功应返回 1");
    let mut vbuf = cbuf(64);
    let mut vlen: c_int = 64;
    let item = c("HARDCOPY");
    pgpl_ffi::pgqinf(item.as_ptr(), vbuf.as_mut_ptr(), &mut vlen);
    assert_eq!(cstr(&vbuf), "YES");
    pgpl_ffi::pgend();
    let bytes = std::fs::read(&path).expect("PPM 文件应已生成");
    std::fs::remove_file(&path).ok();
    assert_eq!(&bytes[..2], b"P6", "PPM 签名");
}

// ---------------------------------------------------------------- 纯计算例程

#[test]
fn ffi_rnd_rnge() {
    extern "C" {
        fn cpgrnd(x: f32, nsub: *mut c_int) -> f32;
        fn cpgrnge(x1: f32, x2: f32, xlo: *mut f32, xhi: *mut f32);
    }
    let mut nsub = 0;
    // SAFETY: extern 例程按 C 约定读写局部变量
    let v = unsafe {
        let a = cpgrnd(1.3, &mut nsub);
        let b = cpgrnd(0.7, &mut nsub);
        let z = cpgrnd(0.0, &mut nsub);
        let mut lo = 0.0f32;
        let mut hi = 0.0f32;
        cpgrnge(0.3, 9.7, &mut lo, &mut hi);
        (a, b, z, lo, hi)
    };
    assert_eq!(v.0, 2.0, "pgrnd(1.3)");
    assert_eq!(nsub, 2);
    assert_eq!(v.1, 1.0, "pgrnd(0.7)");
    assert_eq!(v.2, 0.0, "pgrnd(0)");
    // 原版 pgrnge.f：两端各留 10% 余量（0.3−0.94 / 9.7+0.94）
    assert!((v.3 - (-0.64)).abs() < 2e-6, "pgrnge lo: {}", v.3);
    assert!((v.4 - 10.64).abs() < 2e-5, "pgrnge hi: {}", v.4);
}

#[test]
fn ffi_pgnumb() {
    extern "C" {
        fn cpgnumb(
            mm: c_int,
            pp: c_int,
            form: c_int,
            string: *mut std::os::raw::c_char,
            nc: *mut c_int,
        );
    }
    let mut buf = cbuf(32);
    let mut nc: c_int = 32;
    // SAFETY: C 例程向局部缓冲写 NUL 结尾串
    let s = unsafe {
        // MM=250, PP=1, FORM=2 → 250×10¹ = 2.5×10^3 的指数形式
        cpgnumb(250, 1, 2, buf.as_mut_ptr(), &mut nc);
        (cstr(&buf), nc)
    };
    assert_eq!(
        s.0, "2.5\\x10\\u3\\d",
        "PGNUMB 指数形式（尾零省略 + \\d 闭合）"
    );
    assert_eq!(s.1, 12);

    let mut buf = cbuf(32);
    let mut nc: c_int = 32;
    unsafe {
        // MM=100, PP=-2, FORM=1 → 1.00，尾零省略后为 "1"
        cpgnumb(100, -2, 1, buf.as_mut_ptr(), &mut nc);
        assert_eq!(cstr(&buf), "1", "PGNUMB 定点形式尾零省略");
        // MM=100, PP=0, FORM=0 → 1×10²，宽度阈值内补零→ "100"；
        // 容量需重新给足（入参是缓冲容量，上次调用后已被回写）
        buf.iter_mut().for_each(|b| *b = 0);
        nc = 32;
        cpgnumb(100, 0, 0, buf.as_mut_ptr(), &mut nc);
        assert_eq!(cstr(&buf), "100", "PGNUMB 自动形式宽度内补零");
        assert_eq!(nc, 3);
        // 缓冲不足：原版输出 '*'（不截断）
        buf.iter_mut().for_each(|b| *b = 0);
        nc = 4;
        cpgnumb(12345, 0, 0, buf.as_mut_ptr(), &mut nc);
        assert_eq!(cstr(&buf), "*", "PGNUMB 溢出写 '*'");
        assert_eq!(nc, 1);
    }
}

#[test]
fn ffi_qinf_version_no_device() {
    // 无设备回落在本测试进程中要求顺序：与 png_pipeline 共锁
    let _guard = session_lock();
    let mut vbuf = cbuf(64);
    let mut vlen: c_int = 64;
    let item = c("VERSION");
    pgpl_ffi::pgqinf(item.as_ptr(), vbuf.as_mut_ptr(), &mut vlen);
    let v = cstr(&vbuf);
    assert!(v.contains("5.2"), "VERSION 应报告兼容性版本: {v}");

    // 未知项：无设备时不可答，缓冲保持空串（原版 IER=0 不写 VALUE）
    let mut vbuf = cbuf(16);
    let mut vlen: c_int = 16;
    let item = c("NO_SUCH_ITEM");
    pgpl_ffi::pgqinf(item.as_ptr(), vbuf.as_mut_ptr(), &mut vlen);
    assert_eq!(cstr(&vbuf), "");
    assert_eq!(vlen, 0);
}
