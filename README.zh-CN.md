<div align="center">

# pgplot-rs

**用 Rust 从零重写、与 [PGPLOT 5.2](ftp://ftp.astro.caltech.edu/pub/pgplot/) API 兼容、无 X11、跨平台的科学绘图库。**

*天文学/物理学界经典绘图库的直接替代品:纯 Rust CPU 渲染,C / C++ / Fortran / Rust 四套接口,
基于 SSH 的轻量远程绘图。*

[`English`](README.md) · `中文`

![License](https://img.shields.io/badge/license-MIT-blue)
![CI](https://github.com/TechWander/pgplot/actions/workflows/ci.yml/badge.svg)
![Rust](https://img.shields.io/badge/rust-1.75%2B-orange)
![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey)
![No X11](https://img.shields.io/badge/X11-free-green)
![Deps](https://img.shields.io/badge/deps-zero-brightgreen)

![pgplot-rs 四面板 demo](assets/hero.png)

</div>

---

PGPLOT 是天文与物理领域沿用三十年的绘图主力。它确实好用——但**硬绑定 X11**,构建
(`makemake` + Fortran 工具链)出了名的脆弱,对 macOS / Windows / 容器 / 远程场景几乎无解。

**pgplot-rs 保留了全部公开例程(`pgopen` / `pgenv` / `pgline` / `pgplot` / `pgcont` / …)
和设备串约定,把整个技术栈用 Rust 重写**——于是你现有的 PGPLOT 代码,能直接编译到一个
不含 X11、不含 libpng、不含 zlib、不含 FreeType 的库上。

> 参考源码位于 [`third_party/pgplot/`](third_party/pgplot/),仅用于 API/行为对齐,**不参与构建**,仍受**原版 PGPLOT (Caltech) 许可约束**——详见 [`NOTICE`](NOTICE)。本仓库的 Rust 实现为 MIT。

---

## ✨ 为什么选 pgplot-rs

| | 原版 PGPLOT | **pgplot-rs** |
|---|---|---|
| macOS / Windows / 容器显示 | ❌ 需 X11(+ XQuartz) | ✅ 原生窗口,或直接出 PNG/SVG |
| 第三方库 | X11 · libpng · zlib · Fortran 运行时 | **无**——纯 Rust 核心 |
| 构建 | `makemake` + 平台目录,脆弱 | `cargo build --release` |
| 远程绘图 | `ssh -X`(重、断连即崩) | **`/RMT`** 图元流协议,走 `ssh -L` |
| 绘图吞吐 | 逐点 Fortran GR 回调 | **~1.4–1.9 M 点/秒**(批量化 + `lto=fat`) |
| 内存安全 | Fortran,FFI 无保护 | Rust + FFI 边界 `catch_unwind` |
| 语言接口 | C / Fortran | C / C++ / **Fortran** / **原生 Rust** |
| API 兼容 | — | **110 / 110** 公开例程,直接替换 |

**还自带:**

- 完整核心绘图:折线 / 散点 / 参数曲线 / Hershey 矢量字体(`\g \f \a \u \d` 转义)/
  世界·归一化·设备坐标变换 / 颜色表 / 等值线 / 灰度与伪彩图像 / 矢量场 / 直方图 / 硬拷贝。
- 后端:**PNG · PPM · PostScript(PS/PSP/CPS/CPSP)· SVG · 窗口 · 远程**。
- 默认构建**零外部依赖**(窗口/展示端为可选的纯 Rust feature)。

**动画**(用同一引擎逐帧渲染,无 X11):

![pgplot-rs 动画:行进的波](assets/animation.gif)

**同一接口,多种后端**——完全相同的绘图代码写成 PNG、SVG、PostScript:

![pgplot-rs 多后端输出](assets/formats.png)

原生 **SVG** 是纯矢量——下面直接内联渲染(无需栅格器):

![pgplot-rs SVG 输出](assets/format.svg)

---

## 🚀 快速上手(30 秒)

```bash
git clone https://github.com/TechWander/pgplot.git
cd pgplot
cargo build --release
cargo run -p pgpl --release --example demo -- /tmp/pgpl_demo.png   # 输出四面板 PNG
```

```rust
// Rust —— pgpl 门面
pgpl::plot("/tmp/curve.png/PNG", |pg| {
    pg.env(0.0, std::f64::consts::TAU, -1.0, 1.0, 0, 0);
    let xs: Vec<f64> = (0..=200).map(|i| i as f64 * std::f64::consts::TAU / 200.0).collect();
    let ys: Vec<f64> = xs.iter().map(|x| x.sin()).collect();
    pg.sci(2);
    pg.plot(&xs, &ys, 'A', false);
    pg.set_labels("x", "sin(x)", "pgplot-rs");
}).unwrap();
```

---

## 📦 编译与安装

需要 **Rust ≥ 1.75**。构建核心库**不需要** C 编译器、Fortran 编译器或任何系统图形库。

```bash
cargo build --release                       # 全部
cargo build -p pgpl-ffi --release           # C/C++ 共享库  → target/release/libpgpl_ffi.so
cargo build -p pgpl-fortran --release       # Fortran 共享库 → target/release/libpgpl_fortran.so
cargo build -p pgpl-remote --features viewer --release   # 本地展示端 → target/release/pgplot-viewer
```

产物在 `target/release/`。可选 feature(`window`、`viewer`)只引入纯 Rust crate
(`winit`、`softbuffer`、`raw-window-handle`)——**依旧无 X11 扩展**。

系统级安装(模拟 `$PGPLOT_DIR`):

```bash
sudo cp crates/pgpl-ffi/include/cpgplot.h /usr/local/include/
sudo cp target/release/libpgpl_ffi.so /usr/local/lib/ && sudo ldconfig
```

---

## 🔧 各语言接口

### Rust

```rust
// 一次性
pgpl::plot("/tmp/plot.svg/SVG", |pg| { /* ... */ }).unwrap();
// 保活句柄,增量绘制
let mut pg = pgpl::open("/tmp/held.png/PNG").unwrap();
pg.env(0.0, 1.0, 0.0, 1.0, 0, 0);
pg.pt(&xs, &ys, 1);
pg.close().unwrap();
```

### C / C++

```c
#include "cpgplot.h"
int id = cpgopen("/tmp/plot.png/PNG");
cpgenv(0.0f, 6.28f, -1.0f, 1.0f, 0, 0);
cpgsci(2);
cpgline(n, x, y);       /* 数组列主序,与 Fortran 一致 */
cpglab("X", "Y", "Title");
cpgclos();
```

头文件:[`crates/pgpl-ffi/include/cpgplot.h`](crates/pgpl-ffi/include/cpgplot.h) · demo:`bash demos/c/build.sh`

### Fortran

```fortran
use pgplot
ier = pgopen('/tmp/plot.png/PNG')
call pgenv(0.0_c_float, 6.28_c_float, -1.0_c_float, 1.0_c_float, 0_c_int, 0_c_int)
call pgline(n, x, y)
call pgclos()
```

模块:[`crates/pgpl-fortran/fortran/pgplot.f90`](crates/pgpl-fortran/fortran/pgplot.f90) ·
现代 `ISO_C_BINDING` 与传统 F77 隐式接口**都支持**。demo:`bash demos/fortran/build.sh`

> 三个 demo 程序(Rust / C / Fortran)产出的图像**逐面板一致**——这是接口与渲染等价性的实测交叉验证。

---

## 🔁 从原版 PGPLOT 迁移

**你的源码不用改,只改编译链接那一行。**

改前(原版 PGPLOT):

```bash
gcc -O2 myprog.c -o myprog -I$PGPLOT_DIR -L$PGPLOT_DIR -lcpgplot -lpgplot -lX11 -lm
```

改后(pgplot-rs):

```bash
gcc -O2 myprog.c -o myprog \
    -I<仓库路径>/crates/pgpl-ffi/include \
    -L<仓库路径>/target/release \
    -lpgpl_ffi -lm -Wl,-rpath,<仓库路径>/target/release
```

| 改动项 | 原 | 现 |
|---|---|---|
| 头文件路径 | `-I$PGPLOT_DIR` | `-I…/crates/pgpl-ffi/include` |
| 库 | `-lcpgplot -lpgplot` | **`-lpgpl_ffi`**(同时导出 `cpgX` 与 `pgX`) |
| X11 | `-lX11` | **删除** |
| PNG/z | `-lpng -lz` | **删除**(PNG 编码内置) |
| 交互设备 | `cpgopen("/x11")` | `cpgopen("/tmp/out.png/PNG")` 或 `/XWIN` 或 `host:port/RMT` |
| Fortran 链接 | `-lpgplot` | **`-lpgpl_fortran`** |

其余全部——例程名、参数顺序、设备串语法、颜色索引、文本转义——与原版公开 API 逐字节兼容。

---

## 📡 基于 SSH 的远程绘图

在无显示的服务器上算图,在笔记本窗口里看——**无需 X11/Wayland/VNC**,一条普通 SSH 端口转发即可。
跨网络的只有设备**图元**,不是位图。

```bash
# 1. 本地:启动展示端
cargo run --release -p pgpl-remote --features viewer --bin pgplot-viewer -- tcp:7777

# 2. 建隧道
ssh -L 7777:localhost:7777 user@remote-server

# 3. 远端:设备串指向 /RMT
#    cpgopen("localhost:7777/RMT")   /   pgpl::open("localhost:7777/RMT")
```

帧协议:`[type: u8][len: u32 LE][payload]`。详见 [`docs/REMOTE.md`](docs/REMOTE.md)。

---

## 🏗️ 架构

四层,每层独立 crate,依赖严格单向向下:

```
pgpl          原生 Rust 门面(open / plot)
pgpl-ffi      C ABI(pgX / cpgX)          pgpl-fortran  Fortran ABI(pgX_)
pgpl-remote   远程图元流协议 + 展示端
pgpl-kern     PGPLOT 5.2 状态机——全部 PG* 例程、Driver trait、图元 Prim
pgpl-drivers  PNG / PPM / PS / SVG / 窗口 / 远程 + 设备串工厂
pgpl-core     帧缓冲 · 光栅化 · Hershey 字体 · 颜色 · 几何 · PNG/DEFLATE 编码
```

详见 [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)。

---

## ⚡ 性能

```bash
cargo run -p pgpl --release --example bench
```

同机实测(128 核服务器,release,产物写 `/dev/null`):

| 负载 | 吞吐 |
|---|---|
| 折线 | ~1.4–1.9 M 点/秒 |
| 散点标记 | ~1.8 M 标记/秒 |
| 等值线 256² | ~10 M 单元/秒 |
| 灰度 512² | ~40 M 像素/秒 |

绘图管线远快于原版逐点 Fortran GR 回调。整图延迟(850×680 约 206 ms)主要来自自研
DEFLATE/PNG 编码器——与原版 libpng 路径同数量级,而绘图本身仅数毫秒。方法学与坦诚取舍见
[`docs/PERFORMANCE.md`](docs/PERFORMANCE.md)。

---

## ✅ 功能完整度

- **公开 API:110 / 110 全部实现**(依据原版自带 `cpg/pgbind_prototypes`),无空壳。
- **后端:实际可用 9 种**(PNG · PPM · PS · PSP · CPS · CPSP · SVG · 窗口 · 远程)。
- 未移植:原版约 70 个冷门驱动(针式/绘图仪机型、CGM、GIF、HPGL、LaTeX,以及 X11 家族——
  已被跨平台窗口路径有意取代)。
- 输出与原版**语义等价**,非逐像素相同(抗锯齿、字体 hinting、刻度位置在亚像素级有差异)。

---

## 🧪 测试

```bash
cargo test --workspace        # 272 项测试,0 失败
cargo clippy --workspace --all-targets -- -D warnings
bash demos/c/build.sh         # C ABI 端到端
bash demos/fortran/build.sh   # Fortran ABI 端到端(需 gfortran)
```

覆盖:内核状态机(163)、核心渲染(58)、驱动(18)、远程协议(15)、FFI(单元 + 集成,含真实
C 编译与像素级颜色往返)、Fortran ABI(显式模块 + 隐式 F77)。缺少对应编译器时,相关集成
测试自动跳过。详见 [`docs/USAGE.md`](docs/USAGE.md)。

---

## 📚 文档

| 文档 | 内容 |
|---|---|
| [架构](docs/ARCHITECTURE.md) | 分层设计、各 crate 职责、`Driver` trait、设计取舍 |
| [使用指南](docs/USAGE.md) | Rust / C / Fortran 用法、设备串、多面板、测试矩阵 |
| [远程绘图](docs/REMOTE.md) | RMT 帧协议、SSH 工作流、`pgplot-viewer` |
| [性能](docs/PERFORMANCE.md) | 基准方法学、实测数据、与原版对照 |
| [文档中心](docs/README.md) / [README English](README.md) | 完整文档导航 |

可运行示例:`demo`(四面板)、`formats`(PNG / SVG / PostScript)、`animation`(逐帧 → GIF)、`bench`。

---

## 📄 许可与致谢

- 本 Rust 实现采用 **MIT License**。
- 本库为 PGPLOT 5.2 公开 API 的**净室(clean-room)从零 Rust 重写**，`crates/` 内**不拷贝原版任何 Fortran / C 源码**。
- **双许可说明**：`third_party/pgplot/` 参考源码版权归加州理工学院 (T. J. Pearson)，仍受原版 PGPLOT 许可约束（见 [`third_party/pgplot/copyright.notice`](third_party/pgplot/copyright.notice) 与仓库 [`NOTICE`](NOTICE)）。
- Hershey 矢量字体源自 Allen V. Hershey / 美国海军武器实验室（公共域）。

**如果 pgplot-rs 帮你摆脱了 X11,点个 ⭐ 能让更多人发现它。**
