//! C/C++ FFI 集成测试：用系统 C 编译器把 `c_abi.c` 链接到
//! `libpgpl_ffi.so`，运行后校验 PNG 产物，验证 cpgplot.h 头文件与
//! 共享库的向后兼容签名可被真实 C 程序直接使用。
//!
//! 无 C 编译器（gcc/cc/clang）时打印提示并跳过，避免误伤纯 Rust CI。
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_cc() -> Option<&'static str> {
    ["cc", "gcc", "clang"].into_iter().find(|&cc| {
        Command::new(cc)
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok()
    })
}

#[test]
fn c_abi_smoke() {
    let cc = match find_cc() {
        Some(c) => c,
        None => {
            eprintln!("跳过 C ABI 测试：未找到 C 编译器");
            return;
        }
    };

    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // 确保 Release 共享库存在。
    let build = Command::new("cargo")
        .args(["build", "-p", "pgpl-ffi", "--release"])
        .status()
        .expect("调用 cargo 失败");
    assert!(build.success(), "cargo build pgpl-ffi 失败");

    let target = manifest.join("../../target/release");
    let out_dir = std::env::temp_dir();
    let bin = out_dir.join("pgpl_c_abi_bin");
    let src = manifest.join("tests/c_abi.c");
    let inc = manifest.join("include");

    // 编译 + 链接到共享库。
    let cc_ok = Command::new(cc)
        .arg("-O2")
        .arg(&src)
        .arg("-I")
        .arg(&inc)
        .arg("-L")
        .arg(&target)
        .arg("-lpgpl_ffi")
        .arg("-lm")
        .arg("-Wl,-rpath")
        .arg(&target)
        .arg("-o")
        .arg(&bin)
        .status()
        .expect("调用 C 编译器失败");
    assert!(cc_ok.success(), "C 编译/链接失败");

    // 运行。
    let run = Command::new(&bin).status().expect("运行 C 测试失败");
    assert!(run.success(), "C 测试程序返回非零");

    // 校验 PNG。
    let png = Path::new("/tmp/pgpl_c_abi.png");
    let bytes = std::fs::read(png).expect("缺少 C 测试 PNG 产物");
    assert!(bytes.len() > 1000, "PNG 过小");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "非法 PNG 签名");
}
