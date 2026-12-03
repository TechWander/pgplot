# 架构设计

pgplot-rs 严格遵循任务书要求的三层分层：**核心渲染引擎 → 后端驱动抽象 → 设备驱动实现**，
并在其上叠加语义内核、多语言 FFI 与远程协议。依赖单向向下，任何上层都不反向依赖下层之外
的模块。

## 1. 分层总览

```
            ┌─────────────── 语言绑定 / 门面 ───────────────┐
            │  pgpl (Rust)   pgpl-ffi (C)   pgpl-fortran (F) │
            └───────────────────────┬───────────────────────┘
                                    │ 只调用内核公开例程
            ┌───────────────────────▼───────────────────────┐
            │        pgpl-kern  —— PGPLOT 语义状态机          │
            │   PlotDevice：env/plot/text/color/image/axes    │
            │   定义后端抽象 trait Driver + 图元 Prim          │
            └───────────────────────┬───────────────────────┘
                    ┌───────────────┴───────────────┐
            ┌───────▼────────┐            ┌─────────▼─────────┐
            │  pgpl-drivers  │            │    pgpl-remote     │
            │ PNG/PPM/PS/SVG │            │ RemoteDriver+viewer│
            │ /窗口 + 工厂    │            │ 图元流协议          │
            └───────┬────────┘            └─────────┬─────────┘
                    └───────────────┬───────────────┘
            ┌───────────────────────▼───────────────────────┐
            │        pgpl-core  —— 渲染引擎（最底层）          │
            │  Frame 帧缓冲 · rasterize 光栅 · Hershey 字体    │
            │  color 调色板 · geom 变换 · png/deflate 编码     │
            └────────────────────────────────────────────────┘
```

## 2. 核心渲染引擎（pgpl-core）

不依赖任何窗口系统或 GPU，全部为确定性纯 CPU 计算：

- **frame**：`Frame` 是 `w×h` 的 RGB 帧缓冲，提供 `clear` / 像素读写 / `checksum` /
  非背景计数（用于测试“是否画了东西”）。
- **rasterize**：扫描线多边形填充（非零环绕规则，支持带孔形状）、抗锯齿折线描边
  （`stroke` / `stroke_path`，支持线型 `Dash`）、圆盘与 `fill_shapes`、索引色贴图
  `draw_indexed`。
- **text**：Hershey 矢量轮廓；`layout` 解析 PGPLOT 转义序列（`\g` 希腊、`\f` 字体切换、
  `\a` 字形号、`\u\d` 上下标、`\b\i\m\rm\n\sf\sp\st\v\w` 等），产出可描边的字形路径，
  支持旋转 `orient`、宽高比 `ratio`、居中 `center`。
- **color**：`ColorMap` 标准 33 色 + 灰度斜坡 + `ctab` 颜色表；索引色与真彩互转。
- **geom**：`Pt` 几何、世界↔归一化↔设备三级坐标变换。
- **png / deflate**：自研 PNG 封装（IHDR/IDAT/IEND + CRC32）与 DEFLATE 编码器
  （fixed-Huffman LZ77，噪声数据自动退化 stored 块），无 zlib/image 外部依赖。

## 3. 后端驱动抽象（pgpl-kern::driver）

内核把“画到哪里”收敛为一个 trait 与一组图元，取代原版逐点 `GRMOVA/GRDLA/...` 调用：

```rust
pub trait Driver {
    fn name(&self) -> &str;
    fn caps(&self) -> Caps;              // 能力位：可显示/可硬拷贝/支持颜色…
    fn page_size(&self) -> (u32, u32);   // 像素
    fn dpi(&self) -> (f32, f32);
    fn open(&mut self) -> Result<(), DevError>;
    fn begin_page(&mut self) -> Result<(), DevError>;
    fn submit(&mut self, prims: &[Prim], ctx: &RenderCtx);  // 光栅化/序列化一批图元
    fn present(&mut self) -> Result<(), DevError>;          // 呈现（窗口 blit / 写文件）
    fn end_page(&mut self) -> Result<(), DevError>;
    fn close(&mut self) -> Result<(), DevError>;
    // 交互：poll / wait_event / wait_cursor / scroll …
}
```

- **Prim**：已消隐（按可见性裁剪后）的设备像素图元——`Move/Draw/Marker/Text/DispText/
  Fill/Clip/Symbol` 等。内核负责消隐与坐标变换，驱动只管落地，保证多后端一致。
- **RenderCtx**：提交时携带调色板、背景色、页高，供驱动解释图元颜色。
- **PlotDevice<D>**：以某个 `D: Driver` 为参数的状态机主体，实现全部 `PG*` 语义例程；
  `Session` 管理多个 `PlotDevice<Box<dyn Driver + Send>>` 以支持 `PGSLCT` 多设备切换。

## 4. 设备驱动实现（pgpl-drivers）

| 驱动 | 落地方式 | 关键点 |
|------|---------|--------|
| `PngDriver` / `PpmDriver` | 图元 → `rasterize` 进 `Frame` → `present` 编码写文件 | 对齐原版 pngdriver 的 850×680 / 85dpi / 256 色 |
| `PsDriver` | 图元 → PostScript 算符流 | `/PS` 纵向、`/CPS` 彩色等，纸张语义照搬 psdriv |
| `SvgDriver` | 图元 → SVG 元素 | 矢量、文本用路径 |
| `window`（feature） | 图元 → `Frame` → `softbuffer` 像素 blit | `winit` 事件循环；**不触碰 X11 扩展** |

`spec::parse` 解析 `<路径>/<类型>` 规格串并支持扩展名推断；`open_driver` 是文件设备工厂。

## 5. 远程绘图（pgpl-remote）

见 [REMOTE.md](REMOTE.md)。远端 `RemoteDriver` 实现同一 `Driver` trait，把 `submit`
的图元序列化为协议帧经 socket 发出；本地 `viewer` 收帧后用 `pgpl-drivers::rasterize`
渲染到窗口或写 PNG。对内核而言远程设备与本地设备完全同构。

## 6. 语言绑定层

- **pgpl-ffi**：`#[no_mangle] extern "C"` 导出 `cpgX` 与 `pgX` 两套符号；每个入口用
  `guard(closure)` 包裹（`catch_unwind` + 会话取用），panic 不越 C 边界。签名逐条对齐
  原版 `pgbind_prototypes`。
- **pgpl-fortran**：导出 `pgX_`（gfortran 默认 `-funderscoring` 改名），遵循三条经
  objdump 验证的原生 F77 ABI：① 标量全按引用；② INTEGER/LOGICAL/REAL 函数结果走寄存器
  返回（非隐藏首参）；③ 字符实参末尾追加按值隐藏长度 `isize`。附 `ISO_C_BINDING` 模块
  `pgplot.f90`（不加 `bind(c)`，交由默认改名链接）。
- **pgpl**：门面 crate，`open`/`plot` 两个便捷函数 + 各层重导出。

## 7. 关键设计取舍

- **图元收敛 vs 逐点回调**：原版 GR 层逐点回调驱动，跨语言开销大；本实现把一次提交的
  图元批量化，既提速又便于多后端一致消隐。
- **自研 DEFLATE**：避免引入 `flate2/image`，保持核心库依赖最小；编码用 fixed-Huffman
  偏重速度，代价是压缩率略逊 zlib（见 PERFORMANCE.md）。
- **窗口为可选 feature**：核心绘图与文件输出零 GUI 依赖，服务器/CI 环境无需显示栈。
