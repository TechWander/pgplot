//! Fortran ABI 集成测试：通过 `gfortran` 编译 ISO_C_BINDING 模块与
//! 两种调用形态（显式模块 / 传统隐式接口 .f），链接 `libpgpl_fortran`
//! 并产出 PNG，验证寄存器返回 + 全引用传参 + 字符隐藏长度约定。
//!
//! 若环境无 `gfortran`，测试打印提示并跳过（返回 Ok），避免在无
//! Fortran 工具链的机器上让 `cargo test` 失败。
use std::path::Path;
use std::process::Command;

#[test]
fn fortran_abi_smoke() {
    // 工具链缺失则跳过。
    let ok = Command::new("gfortran")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    if ok.is_err() {
        eprintln!("跳过 Fortran ABI 测试：未找到 gfortran");
        return;
    }

    // 先确保 Release 库存在（脚本内部也会兜底构建）。
    let build = Command::new("cargo")
        .args(["build", "-p", "pgpl-fortran", "--release"])
        .status()
        .expect("调用 cargo 失败");
    assert!(build.success(), "cargo build pgpl-fortran 失败");

    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("run_smoke.sh");
    let run = Command::new("bash")
        .arg(&script)
        .status()
        .expect("运行 run_smoke.sh 失败");
    assert!(run.success(), "Fortran 冒烟脚本执行失败");

    for f in ["/tmp/pgpl_fortran_mod.png", "/tmp/pgpl_fortran_impl.png"] {
        let meta = std::fs::metadata(f).unwrap_or_else(|e| panic!("缺少 PNG 产物 {f}: {e}"));
        assert!(meta.len() > 1000, "{f} 过小，疑似空白图");
        let head = std::fs::read(f).unwrap();
        assert_eq!(&head[..8], b"\x89PNG\r\n\x1a\n", "{f} 非合法 PNG");
    }
}
