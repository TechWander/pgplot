//! SVG 矢量文件驱动。
//!
//! 原版 PGPLOT 5.2 无 SVG 驱动；按任务要求补齐。页面规格与 PNG 驱动
//! 一致（850×680 @ 85 dpi），便于两种后端互换比较。
//!
//! 实现要点：
//! - 像素坐标（y 向下）直接与 SVG 坐标系一致，无需翻转；
//! - 文本/marker 已由内核离散化为描边与填充图元；
//! - 阴影线填充先经 [`super::rasterize::expand_for_vector`] 展开为线段；
//! - 裁剪用 `<clipPath>` + `<g clip-path>` 的开闭组实现；
//! - 索引图像渲染进临时帧缓冲后以 PNG data-URI 嵌入 `<image>`。

use std::io::{BufWriter, Write};
use std::path::PathBuf;

use pgpl_core::frame::Frame;
use pgpl_core::png;
use pgpl_kern::driver::{Caps, DevError, Driver, FillStyle, LineStyle, Prim, RenderCtx};

/// SVG 硬拷贝驱动。
pub struct SvgDriver {
    file: PathBuf,
    w: Option<BufWriter<std::fs::File>>,
    page_started: bool,
    page_no: u32,
    /// 裁剪组嵌套层数（`<g>` 开闭平衡）
    clip_open: usize,
}

impl SvgDriver {
    /// 以输出文件路径构造（缺省 `pgplot.svg`）。
    pub fn new(file: impl Into<PathBuf>) -> SvgDriver {
        SvgDriver {
            file: file.into(),
            w: None,
            page_started: false,
            page_no: 0,
            clip_open: 0,
        }
    }

    /// 页面像素尺寸（与 PNG 驱动一致）。
    pub const PAGE: (u32, u32) = (850, 680);
    /// 页面分辨率（像素/英寸）。
    pub const DPI: f32 = 85.0;

    fn emit(&mut self, s: &str) {
        if let Some(w) = &mut self.w {
            let _ = w.write_all(s.as_bytes());
        }
    }

    fn emit_line(&mut self, s: &str) {
        if let Some(w) = &mut self.w {
            let _ = w.write_all(s.as_bytes());
            let _ = w.write_all(b"\n");
        }
    }
}

fn rgb_css(r: u8, g: u8, b: u8) -> String {
    format!("#{:02X}{:02X}{:02X}", r, g, b)
}

fn dash_attr(style: &LineStyle, width: f32) -> String {
    match style {
        LineStyle::Solid => String::new(),
        LineStyle::Dash { pat, .. } => {
            let segs: Vec<String> = pat
                .iter()
                .filter(|v| **v > 0.0)
                .map(|v| format!("{:.2}", v * width.max(0.1).sqrt()))
                .collect();
            if segs.is_empty() {
                String::new()
            } else {
                format!(" stroke-dasharray=\"{}\"", segs.join(","))
            }
        }
    }
}

fn path_d(pts: &[pgpl_core::geom::Pt]) -> String {
    let mut s = String::with_capacity(pts.len() * 14);
    for (i, p) in pts.iter().enumerate() {
        s.push_str(&format!(
            "{}{:.2} {:.2} ",
            if i == 0 { "M" } else { "L" },
            p.x,
            p.y
        ));
    }
    s
}

impl Driver for SvgDriver {
    fn name(&self) -> &str {
        "SVG"
    }

    fn caps(&self) -> Caps {
        Caps {
            can_hardcopy: true,
            color: true,
            max_ci: 255,
            ..Caps::default()
        }
    }

    fn page_size(&self) -> (u32, u32) {
        Self::PAGE
    }

    fn dpi(&self) -> (f32, f32) {
        (Self::DPI, Self::DPI)
    }

    fn open(&mut self) -> Result<(), DevError> {
        if let Some(dir) = self.file.parent() {
            if !dir.as_os_str().is_empty() && !dir.is_dir() {
                return Err(DevError::Open(format!(
                    "directory not found: {}",
                    dir.display()
                )));
            }
        }
        self.w = Some(BufWriter::new(std::fs::File::create(&self.file)?));
        self.page_no = 0;
        self.clip_open = 0;
        Ok(())
    }

    fn begin_page(&mut self) -> Result<(), DevError> {
        // 多页时以同一文件续写（页面用 <g> 分组），close 时收尾。
        // 需要独立文件请每页换一个驱动实例。
        if !self.page_started {
            if self.page_no == 0 {
                self.emit_line("<?xml version=\"1.0\" encoding=\"UTF-8\"?>");
                self.emit_line(&format!(
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">",
                    Self::PAGE.0,
                    Self::PAGE.1,
                    Self::PAGE.0,
                    Self::PAGE.1
                ));
            }
            self.page_no += 1;
            self.emit_line(&format!("<g id=\"page{}\">", self.page_no));
            self.page_started = true;
        }
        Ok(())
    }

    fn submit(&mut self, prims: &[Prim], ctx: &RenderCtx<'_>) {
        if !self.page_started {
            let _ = self.begin_page();
        }
        for p in super::rasterize::expand_for_vector(prims) {
            self.emit_prim(&p, ctx);
        }
    }

    fn present(&mut self) -> Result<(), DevError> {
        if let Some(w) = &mut self.w {
            w.flush()?;
        }
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), DevError> {
        while self.clip_open > 0 {
            self.emit_line("</g>");
            self.clip_open -= 1;
        }
        self.emit_line("</g>");
        self.page_started = false;
        Ok(())
    }

    fn close(&mut self) -> Result<(), DevError> {
        if self.page_started {
            let _ = self.end_page();
        }
        self.emit_line("</svg>");
        if let Some(w) = &mut self.w {
            w.flush()?;
        }
        Ok(())
    }

    fn checksum(&self) -> u64 {
        0
    }
}

impl SvgDriver {
    fn emit_prim(&mut self, p: &Prim, ctx: &RenderCtx<'_>) {
        match p {
            Prim::Stroke {
                pts,
                width,
                style,
                color,
            } => {
                if pts.len() < 2 {
                    return;
                }
                let rgb = ctx.colors.get(*color as i32);
                self.emit(&format!(
                    "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{}",
                    path_d(pts),
                    rgb_css(rgb.r, rgb.g, rgb.b),
                    width.max(0.1),
                    dash_attr(style, *width)
                ));
                self.emit_line("/>");
            }
            Prim::Fill {
                rings,
                color,
                style,
                ..
            } => {
                if *style != FillStyle::Solid {
                    return;
                }
                let rgb = ctx.colors.get(*color as i32);
                let mut d = String::new();
                for ring in rings {
                    if ring.len() < 3 {
                        continue;
                    }
                    d.push_str(&path_d(ring));
                    d.push_str("Z ");
                }
                self.emit_line(&format!(
                    "<path d=\"{}\" fill=\"{}\" fill-rule=\"nonzero\" stroke=\"none\"/>",
                    d,
                    rgb_css(rgb.r, rgb.g, rgb.b)
                ));
            }
            Prim::Image {
                dst,
                img,
                cmap,
                smooth,
            } => {
                let r = dst.normalized();
                // 渲染进临时帧缓冲，再以 PNG data-URI 嵌入
                let (w, h) = (
                    (r.x1 - r.x0).round().max(1.0) as u32,
                    (r.y1 - r.y0).round().max(1.0) as u32,
                );
                let mut fr = Frame::new(w, h);
                pgpl_core::raster::draw_indexed(
                    &mut fr,
                    (0.0, 0.0, w as f32, h as f32),
                    img,
                    cmap,
                    *smooth,
                );
                let png = png::encode_frame(&fr);
                self.emit_line(&format!(
                    "<image x=\"{:.2}\" y=\"{:.2}\" width=\"{}\" height=\"{}\" preserveAspectRatio=\"none\" xlink:href=\"data:image/png;base64,{}\"/>",
                    r.x0,
                    r.y0,
                    w,
                    h,
                    b64(&png)
                ));
            }
            Prim::Clip { rect } => match rect {
                Some((x0, y0, x1, y1)) => {
                    let id = format!("clip{}x{}", self.page_no, self.clip_open);
                    self.emit_line(&format!(
                        "<clipPath id=\"{}\"><rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\"/></clipPath>",
                        id,
                        x0.min(*x1),
                        y0.min(*y1),
                        (x1 - x0).abs(),
                        (y1 - y0).abs()
                    ));
                    self.emit_line(&format!("<g clip-path=\"url(#{})\">", id));
                    self.clip_open += 1;
                }
                None => {
                    while self.clip_open > 0 {
                        self.emit_line("</g>");
                        self.clip_open -= 1;
                    }
                }
            },
        }
    }
}

/// 极简 base64 编码（标准字母表 + 填充）。
fn b64(data: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TBL[(n >> 18) as usize & 63] as char);
        out.push(TBL[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            TBL[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            TBL[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pgpl_core::color::ColorMap;
    use pgpl_core::geom::Pt;
    use pgpl_core::image::Image;

    fn ctx() -> RenderCtx<'static> {
        let cmap: &'static ColorMap = Box::leak(Box::new(ColorMap::standard(16)));
        RenderCtx {
            colors: cmap,
            bg: pgpl_core::color::Rgb::new(255, 255, 255),
            page_h: 680.0,
        }
    }

    #[test]
    fn writes_svg_with_prims() {
        let dir = std::env::temp_dir().join("pgpl-drivers-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t1.svg");
        let mut d = SvgDriver::new(&path);
        d.open().unwrap();
        d.begin_page().unwrap();
        d.submit(
            &[
                Prim::Stroke {
                    pts: vec![Pt::new(10.0, 10.0), Pt::new(840.0, 670.0)],
                    width: 2.0,
                    style: LineStyle::Solid,
                    color: 1,
                },
                Prim::Clip {
                    rect: Some((0.0, 0.0, 400.0, 500.0)),
                },
                Prim::Stroke {
                    pts: vec![Pt::new(0.0, 0.0), Pt::new(100.0, 100.0)],
                    width: 1.0,
                    style: LineStyle::Solid,
                    color: 1,
                },
                Prim::Clip { rect: None },
            ],
            &ctx(),
        );
        d.end_page().unwrap();
        d.close().unwrap();
        let s = std::fs::read_to_string(&path).unwrap();
        assert!(s.contains("<svg"), "SVG 根元素");
        assert!(s.contains("</svg>"), "闭合标签");
        assert!(s.contains("<path d=\"M"), "描边路径");
        assert!(s.contains("clipPath"), "裁剪定义");
        assert!(s.contains("clip-path=\"url(#"), "裁剪引用");
        // 开闭平衡：clipPath 自闭，<g> 与 </g> 数量相等
        assert_eq!(
            s.matches("<g ").count(),
            s.matches("</g>").count(),
            "组标签平衡"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn image_embeds_data_uri() {
        let dir = std::env::temp_dir().join("pgpl-drivers-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t2.svg");
        let mut d = SvgDriver::new(&path);
        d.open().unwrap();
        d.begin_page().unwrap();
        let img = Image::from_data(2, 2, vec![1, 2, 3, 4]).unwrap();
        d.submit(
            &[Prim::Image {
                dst: pgpl_core::geom::Rect::new(10.0, 10.0, 60.0, 50.0),
                img: std::sync::Arc::new(img),
                cmap: std::sync::Arc::new(ColorMap::standard(16)),
                smooth: false,
            }],
            &ctx(),
        );
        d.end_page().unwrap();
        d.close().unwrap();
        let s = std::fs::read_to_string(&path).unwrap();
        assert!(s.contains("data:image/png;base64,"), "PNG data URI");
        assert!(s.contains("<image"), "image 元素");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn b64_matches_reference_vector() {
        // RFC 4648 参考向量
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"foob"), "Zm9vYg==");
        assert_eq!(b64(b"fooba"), "Zm9vYmE=");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
    }
}
