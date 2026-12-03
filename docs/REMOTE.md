# 远程绘图协议（RMT）

pgplot-rs 提供一套**轻量、自定义**的绘图协议，实现“远端执行绘图代码、本地窗口展示”，
作用等价于 X11 forwarding，但**不依赖 X11 / Wayland / VNC**，只需一条普通 SSH 端口转发。

## 设计目标

- 只传**内核图元流**（已消隐的设备像素图元），不传像素位图，带宽远低于截图方案；
- 本地渲染复用与文件输出**完全相同**的 `pgpl-drivers::rasterize` + 窗口 UI，保证像素级
  一致；
- 对内核而言，远程设备与本地设备同构——任何 `PG*` 例程、任何语言接口都能直接选 `/RMT`。

## 传输与拓扑

```
┌─── 远端服务器 ───┐        SSH 隧道 (ssh -L)        ┌─── 本地机器 ───┐
│ 绘图程序          │   TCP/Unix socket 图元流          │ pgplot-viewer  │
│ PGOPEN(.../RMT)  │ ───────────────────────────────► │ 收帧→光栅化→窗口 │
│ RemoteDriver     │ ◄─────────────────────────────── │ 回传 Cursor/Key │
└──────────────────┘        交互事件                     └────────────────┘
```

- **连接方向**：远端 `RemoteDriver` 作为客户端，连接到 `host:port/RMT` 指定的地址；
  本地 `pgplot-viewer` 作为服务端监听。
- **地址形式**：`tcp:7777`（本地监听端口）、`unix:/tmp/pgplot.sock`（同机 Unix socket）。
  远端规格串里的地址（`localhost:7777/RMT`）经 SSH 隧道映射到本地监听端口。

## 帧格式

每帧：`[type: u8][len: u32 little-endian][payload: len 字节]`。

**远端 → 展示端**（`ToViewer`）：

| type | 消息 | payload |
|------|------|---------|
| 1 | `Open` | 页面宽高 `w,h:u32` + 分辨率 `dpix,dpiy:f32` |
| 2 | `BeginPage` | 空；新页开始，首个 `Prims` 前用背景清屏 |
| 3 | `Prims` | 背景 `Rgb` + 页高 `f32` + 色表 `Vec<Rgb>` + 一批图元 `Vec<Prim>` |
| 4 | `Present` | 空；提交当前帧显示（窗口 blit / `--png` 落盘） |
| 5 | `EndPage` | 空；页结束 |
| 6 | `Erase` | 空；清屏 |
| 7 | `Close` | 空；关闭连接 |

**展示端 → 远端**（`ToRemote`）：

| 消息 | 含义 |
|------|------|
| `Cursor { x, y }` | 游标像素坐标（应答 `PGBAND` / `PGCURS`） |
| `Key(u8)` | 键盘字符码 |

图元编码覆盖 `Move/Draw/Marker/Text/Fill/Clip/Symbol` 及线型（实线/虚线）、填充样式
（实心/边框/内部/阴影）等；`Prims` 帧自带渲染上下文（背景色、页高、调色板），使展示端
无需事先知道远端状态即可独立渲染。

## 使用步骤

### 1. 本地启动展示端

需以 `viewer` feature 构建（内部启用 `window`）：

```sh
cargo run --release -p pgpl-remote --features viewer --bin pgplot-viewer -- tcp:7777
```

参数：

```
pgplot-viewer [tcp:端口 | unix:路径] [--png 输出.png] [--headless]
```

- 缺省监听 `tcp:7777`；
- `--png out.png`：每次 `Present` 覆盖写出当前页（无窗口观察途径）；
- `--headless`：不开窗口，纯收集/落盘，用于 CI 与调试。

### 2. 建立 SSH 隧道

```sh
ssh -L 7777:localhost:7777 user@remote-host
```

把本地 7777 转发到远端 7777（远端程序将连接 `localhost:7777`）。

### 3. 远端绘图

把设备规格串写成远程类型即可，其余代码与本地绘图完全一致：

```c
cpgopen("localhost:7777/RMT");   /* C */
```
```fortran
ier = pgopen('localhost:7777/RMT')   /* Fortran */
```
```rust
let mut pg = pgpl::open("localhost:7777/RMT")?;   /* Rust */
```

### 无隧道的同机 / 直连演示

```sh
# 终端 A：本地监听
cargo run --release -p pgpl-remote --features viewer --bin pgplot-viewer -- tcp:7777
# 终端 B：直接连（不经 SSH）
cargo run --release -p pgpl --example demo -- localhost:7777/RMT
```

## 事件与断开语义

展示端是唯一事件源；远端 `RemoteDriver::poll` / `wait_event` / `wait_cursor` 拉取交互。
连接断开时 `wait_event` 返回 `None`，与原版设备断开语义一致，绘图循环可据此优雅退出。

## 安全性

协议本身不含认证/加密，依赖底层通道：生产环境应始终通过 `ssh -L`（或 `ssh -D`/
`stunnel`）承载，切勿把 `pgplot-viewer` 的 TCP 端口直接暴露到不可信网络。
