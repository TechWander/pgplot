# 使用指南

面向三种语言接口的落地说明。示例均可在仓库内直接构建运行；demo 产物彼此逐面板一致。

## 目录

- [通用概念](#通用概念)
- [Rust](#rust)
- [C / C++](#c--c)
- [Fortran](#fortran)
- [远程绘图](#远程绘图)
- [测试](#测试)

---

## 通用概念

### 设备规格串

所有接口共用 PGPLOT 约定的设备串 `<路径>/<类型>`：

| 写法 | 含义 |
|------|------|
| `/tmp/a.png/PNG` | 写 PNG 到 `/tmp/a.png` |
| `fig/SVG` | 写 SVG 到 `fig` |
| `out.ps/CPS` | 彩色 PostScript |
| `/PNG` | 缺省文件名（`pgplot.png`） |
| `a.png` | 省略类型，按扩展名推断为 PNG |
| `localhost:7777/RMT` | 远程展示端（见[远程绘图](#远程绘图)） |

### 典型绘图流程

```
open → [subp/pani 面板] → env（建坐标系+画框） → 绘图例程 → lab/ptxt 标注 → close
```

- `env(xmin,xmax,ymin,ymax,just,axis)`：设定世界坐标窗口并画框与刻度。`just=1` 强制等
  比例；`axis` 控制画哪几条轴（合法值 `-2,-1,0,1,2,10,20,30`，其余报警并退回默认）。
- 多面板：`subp(nx,ny)` 之后，每调用一次 `env` 会自动推进到下一格（`PGPAGE` 语义），
  按 TL→TR→BL→BR 顺序填满一页。**不要**再手动 `pani`，否则会二次推进导致换页。
- 颜色：`sci(i)` 选色（1=前景、2=绿、3=红、4=品红、5=青、6=黄、7=蓝…）；`scr`/`qcr`
  自定义色槽；`ctab` 设颜色表。
- 文本转义：`\g` 希腊、`\f` 字体（I 斜体 / R 罗马）、`\a` 字形号、`\u`/`\d` 上下标等。

---

## Rust

门面 crate [`pgpl`](../crates/pgpl) 提供两个入口：

```rust
// 一次性：打开 → 闭包绘图 → 自动 close 落盘
pgpl::plot("/tmp/curve.png/PNG", |pg| {
    pg.env(0.0, 10.0, 0.0, 100.0, 0, 0);
    let xs: Vec<f64> = (0..=10).map(|i| i as f64).collect();
    let ys: Vec<f64> = xs.iter().map(|x| x * x).collect();
    pg.plot(&xs, &ys, 'A', false);
}).unwrap();

// 保活句柄：跨多次调用增量绘制
let mut pg = pgpl::open("/tmp/held.svg/SVG").unwrap();
pg.env(0.0, 1.0, 0.0, 1.0, 0, 0);
pg.pt(&xs, &ys, 1);
pg.close().unwrap();
```

`pg` 即 `PlotDevice`，暴露全部内核例程（`line`/`plot`/`pt`/`cont`/`gray`/`vect`/
`poly`/`rect`/`circ`/`bin`/`hist`/`svp`/`swin`/`sci`/`slw`/`sch`/`ptxt`/`mtxt`/
`set_labels`/`draw_labels`/`qinf`/…）。底层类型经 `pgpl::pgpl_kern`、`pgpl::pgpl_core`
等重导出可直接使用。

运行 demo / 基准：

```sh
cargo run -p pgpl --release --example demo  -- /tmp/pgpl_demo.png
cargo run -p pgpl --release --example bench
```

---

## C / C++

包含头文件 [`cpgplot.h`](../crates/pgpl-ffi/include/cpgplot.h)，链接 `libpgpl_ffi.so`：

```c
#include "cpgplot.h"
int id = cpgopen("/tmp/plot.png/PNG");
if (id <= 0) { /* 失败 */ }
cpgenv(0.0f, 6.28f, -1.0f, 1.0f, 0, 0);
cpgsci(2);
cpgline(n, x, y);
cpgptxt(3.14f, 0.9f, 0.0f, 0.5f, "sin(x)");
cpglab("X", "Y", "Title");
cpgclos();
```

- 每个例程同时有 `cpgX`（C）与 `pgX`（Fortran 风格别名）两个同名实现符号。
- 数组按列主序（与 Fortran 一致）传入；`cpgcont/cpggray` 的 `tr` 为 `float[6]`。

构建运行 demo：

```sh
bash demos/c/build.sh      # 自动 cargo build -p pgpl-ffi --release，再 gcc 链接
```

手工链接：

```sh
cargo build -p pgpl-ffi --release
gcc -O2 myprog.c -I crates/pgpl-ffi/include \
    -L target/release -lpgpl_ffi -lm -Wl,-rpath,$PWD/target/release
```

---

## Fortran

两种用法都支持：

### A. 现代模块（显式接口，推荐）

```fortran
use pgplot
use, intrinsic :: iso_c_binding
implicit none
integer(c_int) :: ier
real(c_float)  :: x(101), y(101)
ier = pgopen('/tmp/plot.png/PNG')
call pgenv(0.0_c_float, 6.28_c_float, -1.0_c_float, 1.0_c_float, 0_c_int, 0_c_int)
call pgline(101, x, y)
call pgclos()
```

模块 [`pgplot.f90`](../crates/pgpl-fortran/fortran/pgplot.f90) 覆盖全部公开例程；
`pgopen/pgcurs/pgrnd` 等返回标量的例程声明为 `function`（寄存器返回），可直接
`ier = pgopen(dev)`。

### B. 传统 F77 隐式接口

老式 `.f` 固定格式源码无需 `use`，直接 `IER=PGOPEN(DEV)` 调用同名符号即可。

构建运行 demo（需 gfortran）：

```sh
bash demos/fortran/build.sh
```

手工：

```sh
cargo build -p pgpl-fortran --release
gfortran -c crates/pgpl-fortran/fortran/pgplot.f90 -J /tmp/fg     # 生成模块
gfortran myprog.f90 -I /tmp/fg -L target/release -lpgpl_fortran \
    -Wl,-rpath,$PWD/target/release
```

> ABI 提示：本库 Fortran 层遵循 gfortran 原生 F77 约定——标量按引用、函数结果走寄存器、
> 字符实参末尾自动追加隐藏长度。请勿给接口体加 `bind(c)`，否则会强制 C 约定导致崩溃。

---

## 远程绘图

见 [REMOTE.md](REMOTE.md)。要点：本地起 `pgplot-viewer`，`ssh -L` 转发端口，远端把
设备串写成 `localhost:7777/RMT`。

---

## 测试

```sh
# Rust 全量（单测 + 集成 + 文档示例）
cargo test --workspace

# 静态检查零告警
cargo clippy --workspace --all-targets

# C ABI 端到端（无 C 编译器则自动跳过）
cargo test -p pgpl-ffi --test c_abi
bash demos/c/build.sh

# Fortran ABI 端到端（无 gfortran 则自动跳过）
cargo test -p pgpl-fortran --test fortran_abi
bash demos/fortran/build.sh
```

覆盖矩阵：

| 层 | 测试 | 关注点 |
|----|------|--------|
| pgpl-core | 单测 | 光栅/字体/颜色/PNG 编码正确性 |
| pgpl-kern | 163 单测 | 状态机每条 `PG*` 例程与边界告警 |
| pgpl-drivers | 单测 | 各驱动产物结构 |
| pgpl-remote | 15 单测 | 协议往返、图元一致性、viewer 事件回传 |
| pgpl-ffi | 单元 + `ffi.rs` + `plot_features.rs` + `c_abi.rs` | 符号、功能广度、真实 C 程序链接 |
| pgpl-fortran | `fortran_abi.rs`（显式模块 + 隐式 F77） | 运行期 ABI 与 PNG 落地 |
| pgpl | 单测 + 文档示例 | 门面 `open/plot` |

集成测试统一校验产物为合法 PNG（签名 + 尺寸 + 非空白像素计数），工具链缺失时打印
提示并跳过，避免误伤纯 Rust 环境。
