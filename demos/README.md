# Demo 集

三种语言各一个 demo，绘制**逐面板一致**的四联图（正弦/散点 + 等值线 + 灰度图像 +
伪随机散点簇），用于交叉验证 Rust / C / Fortran 接口与渲染管线的等价性。

| demo | 源码 | 构建运行 | 产物 |
|------|------|---------|------|
| Rust | [`crates/pgpl/examples/demo.rs`](../crates/pgpl/examples/demo.rs) | `cargo run -p pgpl --release --example demo -- /tmp/pgpl_demo.png` | `/tmp/pgpl_demo.png` |
| C | [`c/demo.c`](c/demo.c) | `bash c/build.sh` | `/tmp/pgpl_c_demo.png` |
| Fortran | [`fortran/demo.f90`](fortran/demo.f90) | `bash fortran/build.sh` | `/tmp/pgpl_fortran_demo.png` |

- C demo 依赖 `cc/gcc/clang`，链接 `libpgpl_ffi.so`（`cpgX` 符号）。
- Fortran demo 依赖 `gfortran`，链接 `libpgpl_fortran.so`（`pgX_` 符号）并使用
  `ISO_C_BINDING` 模块 `crates/pgpl-fortran/fortran/pgplot.f90`。
- 两个 `build.sh` 会在缺少 Release 库时自动执行对应的 `cargo build --release`。

校验产物（尺寸 / 颜色数 / 非空白像素）：

```sh
python3 ../tools/verify_png.py /tmp/pgpl_c_demo.png
```

性能基准见 [`crates/pgpl/examples/bench.rs`](../crates/pgpl/examples/bench.rs)：

```sh
cargo run -p pgpl --release --example bench
```
