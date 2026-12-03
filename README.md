<div align="center">

# pgplot-rs

**A from-scratch Rust rewrite of [PGPLOT 5.2](ftp://ftp.astro.caltech.edu/pub/pgplot/) — API-compatible, X11-free, cross-platform.**

*Drop-in replacement for the legendary astronomy/physics plotting library, with pure-Rust
CPU rendering, C / C++ / Fortran / Rust bindings, and lightweight SSH-based remote plotting.*

`English` · [`中文`](README.zh-CN.md)

![License](https://img.shields.io/badge/license-MIT-blue)
![CI](https://github.com/TechWander/pgplot/actions/workflows/ci.yml/badge.svg)
![Rust](https://img.shields.io/badge/rust-1.75%2B-orange)
![Platform](https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey)
![No X11](https://img.shields.io/badge/X11-free-green)
![Deps](https://img.shields.io/badge/deps-zero-brightgreen)

![pgplot-rs four-panel demo](assets/hero.png)

</div>

---

PGPLOT has been the workhorse plotting library of astronomy and physics for three decades.
It works — but it's hard-wired to **X11**, its build (`makemake` + Fortran toolchain) is
notoriously fragile, and it has no story for macOS / Windows / containers / remote workflows.

**pgplot-rs keeps every public routine (`pgopen` / `pgenv` / `pgline` / `pgplot` / `pgcont` / …)
and every device-string convention, and re-implements the whole stack in Rust** — so your existing
PGPLOT code compiles against a library that has no X11, no libpng, no zlib, no FreeType.

> Reference sources live in [`third_party/pgplot/`](third_party/pgplot/) for API/behavior parity only; they are **not** part of the build, and remain under the **original PGPLOT (Caltech) license** — see [`NOTICE`](NOTICE). Our Rust implementation is MIT.

---

## ✨ Why pgplot-rs

| | Original PGPLOT | **pgplot-rs** |
|---|---|---|
| Display on macOS / Windows / containers | ❌ needs X11 (+ XQuartz) | ✅ native window, or just write PNG/SVG |
| Third-party libs | X11 · libpng · zlib · Fortran runtime | **none** — pure Rust core |
| Build | `makemake` + platform dirs, fragile | `cargo build --release` |
| Remote plotting | `ssh -X` (heavy, breaks on disconnect) | **`/RMT`** primitive-stream protocol over `ssh -L` |
| Plot throughput | per-point Fortran GR callbacks | **~1.4–1.9 M pts/s** (batched, `lto=fat`) |
| Memory safety | Fortran, unchecked FFI | Rust + `catch_unwind` FFI boundary |
| Language bindings | C / Fortran | C / C++ / **Fortran** / **idiomatic Rust** |
| API compatibility | — | **110 / 110** public routines, drop-in |

**Also ships:**

- Full core plotting: lines, markers, parametric curves, Hershey vector fonts with
  `\g \f \a \u \d` escapes, world/normal/device coordinate transforms, color tables,
  contours, grayscale & pseudo-color images, vector fields, histograms, hardcopy.
- Backends: **PNG · PPM · PostScript (PS/PSP/CPS/CPSP) · SVG · window · remote**.
- Zero external dependencies in the default build (window/viewer are opt-in *pure-Rust* features).

**Animation** (rendered frame-by-frame with the same engine, no X11):

![pgplot-rs animation: traveling waves](assets/animation.gif)

**One API, many backends** — the identical drawing written to PNG, SVG and PostScript:

![pgplot-rs multi-backend output](assets/formats.png)

The native **SVG** is fully vector — rendered inline below (no rasterizer needed):

![pgplot-rs SVG output](assets/format.svg)

---

## 🚀 Quick start (30 seconds)

```bash
git clone https://github.com/TechWander/pgplot.git
cd pgplot
cargo build --release
cargo run -p pgpl --release --example demo -- /tmp/pgpl_demo.png   # writes a 4-panel PNG
```

```rust
// Rust — the `pgpl` facade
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

## 📦 Build & install

Requires **Rust ≥ 1.75**. No C compiler, no Fortran compiler, no system graphics libraries
needed to build the core library.

```bash
cargo build --release                       # everything
cargo build -p pgpl-ffi --release           # C/C++ shared lib   → target/release/libpgpl_ffi.so
cargo build -p pgpl-fortran --release       # Fortran shared lib  → target/release/libpgpl_fortran.so
cargo build -p pgpl-remote --features viewer --release   # local viewer → target/release/pgplot-viewer
```

Artifacts land in `target/release/`. Optional features (`window`, `viewer`) pull in only
pure-Rust crates (`winit`, `softbuffer`, `raw-window-handle`) — still **no X11 extensions**.

To install system-wide (mimics `$PGPLOT_DIR`):

```bash
sudo cp crates/pgpl-ffi/include/cpgplot.h /usr/local/include/
sudo cp target/release/libpgpl_ffi.so /usr/local/lib/ && sudo ldconfig
```

---

## 🔧 Language bindings

### Rust

```rust
// one-shot
pgpl::plot("/tmp/plot.svg/SVG", |pg| { /* ... */ }).unwrap();
// handle you can keep drawing into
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
cpgline(n, x, y);       /* arrays are column-major, like Fortran */
cpglab("X", "Y", "Title");
cpgclos();
```

Header: [`crates/pgpl-ffi/include/cpgplot.h`](crates/pgpl-ffi/include/cpgplot.h) · Demo: `bash demos/c/build.sh`

### Fortran

```fortran
use pgplot
ier = pgopen('/tmp/plot.png/PNG')
call pgenv(0.0_c_float, 6.28_c_float, -1.0_c_float, 1.0_c_float, 0_c_int, 0_c_int)
call pgline(n, x, y)
call pgclos()
```

Module: [`crates/pgpl-fortran/fortran/pgplot.f90`](crates/pgpl-fortran/fortran/pgplot.f90) ·
Both modern `ISO_C_BINDING` **and** classic F77 implicit interfaces are supported.
Demo: `bash demos/fortran/build.sh`

> All three demo programs (Rust / C / Fortran) produce **panel-identical** images — a live
> cross-check of API and rendering equivalence.

---

## 🔁 Migrating from original PGPLOT

**Your source code does not change.** Only the compiler link line does.

Before (original PGPLOT):

```bash
gcc -O2 myprog.c -o myprog -I$PGPLOT_DIR -L$PGPLOT_DIR -lcpgplot -lpgplot -lX11 -lm
```

After (pgplot-rs):

```bash
gcc -O2 myprog.c -o myprog \
    -I<repo>/crates/pgpl-ffi/include \
    -L<repo>/target/release \
    -lpgpl_ffi -lm -Wl,-rpath,<repo>/target/release
```

| Change | From | To |
|---|---|---|
| Header path | `-I$PGPLOT_DIR` | `-I…/crates/pgpl-ffi/include` |
| Libraries | `-lcpgplot -lpgplot` | **`-lpgpl_ffi`** (exports both `cpgX` and `pgX`) |
| X11 | `-lX11` | **remove** |
| PNG/z | `-lpng -lz` | **remove** (PNG encoding is built in) |
| Interactive device | `cpgopen("/x11")` | `cpgopen("/tmp/out.png/PNG")` or `/XWIN` or `host:port/RMT` |
| Fortran link | `-lpgplot` | **`-lpgpl_fortran`** |

Everything else — routine names, argument order, device-string syntax, color indices,
text escapes — is byte-for-byte compatible with the public PGPLOT API.

---

## 📡 Remote plotting over SSH

Plot on a headless server, view in a window on your laptop — **no X11/Wayland/VNC**, just a
normal SSH port-forward. Only device *primitives* cross the wire, not bitmaps.

```bash
# 1. On your laptop — start the viewer
cargo run --release -p pgpl-remote --features viewer --bin pgplot-viewer -- tcp:7777

# 2. Tunnel
ssh -L 7777:localhost:7777 user@remote-server

# 3. On the server — point the device string at /RMT
#    cpgopen("localhost:7777/RMT")   /   pgpl::open("localhost:7777/RMT")
```

Frame protocol: `[type: u8][len: u32 LE][payload]`. See [`docs/REMOTE.md`](docs/REMOTE.md).

---

## 🏗️ Architecture

Four layers, each an independent crate with strictly one-way dependencies:

```
pgpl          idiomatic Rust facade (open / plot)
pgpl-ffi      C ABI (pgX / cpgX)          pgpl-fortran  Fortran ABI (pgX_)
pgpl-remote   remote primitive protocol + viewer
pgpl-kern     PGPLOT 5.2 state machine — every PG* routine, the Driver trait, Prims
pgpl-drivers  PNG / PPM / PS / SVG / window / remote + device-string factory
pgpl-core     framebuffer · rasterizer · Hershey fonts · color · geometry · PNG/DEFLATE
```

Details in [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

---

## ⚡ Performance

```bash
cargo run -p pgpl --release --example bench
```

Same-machine measurements (128-core server, release, output to `/dev/null`):

| Workload | Throughput |
|---|---|
| Polyline | ~1.4–1.9 M pts/s |
| Scatter markers | ~1.8 M marks/s |
| Contour 256² | ~10 M cells/s |
| Grayscale 512² | ~40 M px/s |

The drawing pipeline is far faster than the original's per-point Fortran GR callbacks. The
full-image latency (~206 ms for 850×680) is dominated by our self-contained DEFLATE/PNG
encoder — comparable to the original's libpng path, with the plotting itself only a few ms.
Methodology and honest trade-offs: [`docs/PERFORMANCE.md`](docs/PERFORMANCE.md).

---

## ✅ Feature parity

- **Public API: 110 / 110 routines implemented** (from PGPLOT's own `cpg/pgbind_prototypes`), no stubs.
- **Backends: 9 in active use** (PNG · PPM · PS · PSP · CPS · CPSP · SVG · window · remote).
- Not ported: ~70 niche original drivers (dot-matrix / plotter models, CGM, GIF, HPGL, LaTeX,
  and the X11 family — deliberately replaced by the cross-platform window path).
- Output is **semantically** equivalent to the original, not necessarily pixel-identical
  (antialiasing, font hinting and tick placement differ at the sub-pixel level).

---

## 🧪 Testing

```bash
cargo test --workspace        # 272 tests, 0 failures
cargo clippy --workspace --all-targets -- -D warnings
bash demos/c/build.sh         # end-to-end C ABI
bash demos/fortran/build.sh   # end-to-end Fortran ABI (needs gfortran)
```

Coverage spans the kernel state machine (163), core renderer (58), drivers (18), remote
protocol (15), FFI (unit + integration incl. real C compilation and pixel-level color
round-trips), and Fortran ABI (explicit module + implicit F77). C/Fortran integration tests
self-skip when the corresponding compiler is absent. Details: [`docs/USAGE.md`](docs/USAGE.md).

---

## 📚 Documentation

| Doc | Contents |
|---|---|
| [Architecture](docs/ARCHITECTURE.md) | layering, crate responsibilities, `Driver` trait, trade-offs |
| [Usage](docs/USAGE.md) | Rust / C / Fortran usage, device strings, subpanels, test matrix |
| [Remote](docs/REMOTE.md) | RMT frame protocol, SSH workflow, `pgplot-viewer` |
| [Performance](docs/PERFORMANCE.md) | methodology, numbers, comparison to the original |
| [中文文档](docs/README.md) / [README 中文](README.zh-CN.md) | Full Chinese documentation |

Runnable examples: `demo` (4-panel), `formats` (PNG / SVG / PostScript), `animation` (frames → GIF), `bench`.

---

## 📄 License & acknowledgments

- This Rust implementation is released under the **MIT License**.
- It is a clean-room, from-scratch Rust rewrite of the PGPLOT 5.2 public API — no
  original PGPLOT Fortran or C source is copied into `crates/`.
- **Dual-license note:** reference sources under `third_party/pgplot/` remain
  copyright California Institute of Technology (T. J. Pearson) and are governed by
  the original PGPLOT license (see [`third_party/pgplot/copyright.notice`](third_party/pgplot/copyright.notice)
  and the repo [`NOTICE`](NOTICE) file).
- Hershey vector fonts from Allen V. Hershey / U.S. Naval Weapons Laboratory (public domain).

**If pgplot-rs saved you from an X11 dependency, a ⭐ helps others find it.**
