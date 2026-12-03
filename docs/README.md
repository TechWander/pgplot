# 文档中心 · Documentation

pgplot-rs 的完整文档。仓库内直接阅读，或访问 [GitHub Pages 站点](https://TechWander.github.io/pgplot/)。

| 文档 | 内容 |
|------|------|
| [主 README（中）](../README.zh-CN.md) / [README (EN)](../README.md) | 项目总览、特性、快速上手、迁移 |
| [ARCHITECTURE.md](ARCHITECTURE.md) | 分层架构、各 crate 职责、`Driver` trait、设计取舍 |
| [USAGE.md](USAGE.md) | Rust / C / Fortran 三语言用法、设备串、多面板、测试矩阵 |
| [REMOTE.md](REMOTE.md) | RMT 远程协议帧格式、SSH 工作流、`pgplot-viewer` 用法 |
| [PERFORMANCE.md](PERFORMANCE.md) | 基准方法学、实测吞吐、与原版对照 |
| [demos/](../demos/) | Rust / C / Fortran 三语言示例说明 |

## 可运行示例

| 示例 | 命令 |
|------|------|
| 四面板静态图 | `cargo run -p pgpl --release --example demo -- /tmp/pgpl_demo.png` |
| 多后端输出（PNG/SVG/PS） | `cargo run -p pgpl --release --example formats -- /tmp/pgpl_formats` |
| 动画（逐帧 → GIF） | `cargo run -p pgpl --release --example animation -- /tmp/pgpl_anim` |
| 性能基准 | `cargo run -p pgpl --release --example bench` |

## 部署站点

本仓库带 [Pages 工作流](../.github/workflows/pages.yml)：推送到 `main`/`master` 后，在
仓库 **Settings → Pages** 选择 **Source: GitHub Actions**，即自动发布 [docs 站点](https://TechWander.github.io/pgplot/)。
