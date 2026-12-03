//! PostScript 矢量文件驱动，对应原版 `psdriver`（`/PS`、`/PSP`、`/CPS`、`/CPSP`）。
//!
//! 忠实采用原版规格：US Letter 纸张、850×1100 像素、100 dpi（1 px = 0.72 pt）。
//! `PS`/`CPS` 为纵向、`PSP`/`CPSP` 为横向（图像旋转 90° 放置）。
//!
//! 实现要点（与原版 psdriv 的策略一致）：
//! - 文本与 marker 已由内核借 Hershey 字形离散化为描边/填充图元，
//!   因此无需内嵌字体（原版同样直接输出笔画）；
//! - 阴影线填充先经 [`super::rasterize::expand_for_vector`] 展开为线段；
//! - 裁剪用 `gsave/clip/grestore` 平衡对实现；
//! - 索引图像输出为 Level 2 `colorimage`（hex 流）。

use std::io::{BufWriter, Write};
use std::path::PathBuf;

use pgpl_kern::driver::{Caps, DevError, Driver, FillStyle, LineStyle, Prim, RenderCtx};

/// PostScript 方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orient {
    /// `/PS`：纵向（8.5×11 英寸纸张）
    Portrait,
    /// `/PSP`：横向（图像旋转 90°）
    Landscape,
}

/// PostScript 硬拷贝驱动。
pub struct PsDriver {
    file: PathBuf,
    orient: Orient,
    /// `None` = 未 open（emit 丢弃）
    w: Option<BufWriter<std::fs::File>>,
    /// 图像像素坐标：portrait 850×1100、landscape 1100×850
    page: (u32, u32),
    page_started: bool,
    page_no: u32,
    /// 已开启的 gsave（裁剪）层数
    clip_open: usize,
    /// 彩色模式（`/CPS` `/CPSP`）；`/PS` `/PSP` 为单色打印模式。
    color: bool,
}

/// 1 像素对应的 PostScript 点数（72 pt / 100 dpi）。
const PT_PER_PX: f32 = 0.72;

impl PsDriver {
    /// 构造驱动；`file` 为输出文件（缺省 `pgplot.ps`）。
    /// `color=false` 为单色打印模式（`/PS` `/PSP`），`true` 为彩色（`/CPS` `/CPSP`）。
    pub fn new(file: impl Into<PathBuf>, orient: Orient, color: bool) -> PsDriver {
        let (w, h) = match orient {
            Orient::Portrait => (850u32, 1100u32),
            Orient::Landscape => (1100u32, 850u32),
        };
        PsDriver {
            file: file.into(),
            orient,
            w: None,
            page: (w, h),
            page_started: false,
            page_no: 0,
            clip_open: 0,
            color,
        }
    }

    /// 纸张尺寸（pt）：portrait 612×792、landscape 792×612。
    fn paper_pt(&self) -> (f32, f32) {
        match self.orient {
            Orient::Portrait => (8.5 * 72.0, 11.0 * 72.0),
            Orient::Landscape => (11.0 * 72.0, 8.5 * 72.0),
        }
    }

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

    /// 图像像素 ( x, y ) → 页面 pt。
    ///
    /// portrait：页面坐标原点左下、y 向上，图像顶行 ( y=0 ) 在纸顶；
    /// landscape：图像逆时针旋转 90°，顶边落在纸张左缘，
    /// `x_px` → 页面纵向、`y_px` → 页面横向。
    fn pt(&self, x: f32, y: f32) -> (f32, f32) {
        match self.orient {
            Orient::Portrait => (x * PT_PER_PX, 11.0 * 72.0 - y * PT_PER_PX),
            Orient::Landscape => (y * PT_PER_PX, x * PT_PER_PX),
        }
    }
}

impl Driver for PsDriver {
    fn name(&self) -> &str {
        match self.orient {
            Orient::Portrait => "PS",
            Orient::Landscape => "PSP",
        }
    }

    fn caps(&self) -> Caps {
        Caps {
            can_hardcopy: true,
            color: self.color,
            max_ci: if self.color { 255 } else { 1 },
            ..Caps::default()
        }
    }

    fn page_size(&self) -> (u32, u32) {
        self.page
    }

    fn dpi(&self) -> (f32, f32) {
        (100.0, 100.0)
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
        let f = std::fs::File::create(&self.file)?;
        self.w = Some(BufWriter::new(f));
        let (pw, ph) = self.paper_pt();
        self.emit_line("%!PS-Adobe-3.0");
        self.emit_line("%%Creator: pgplot-rs (PGPLOT 5.2 compatible)");
        self.emit(&format!("%%Title: {}\n", self.file.display()));
        self.emit_line(&format!("%%BoundingBox: 0 0 {} {}", pw as i32, ph as i32));
        self.emit_line("%%Pages: (atend)");
        self.emit_line("%%EndComments");
        self.emit_line("/m {moveto} def /l {lineto} def /cp {closepath} def");
        self.emit_line("/np {newpath} def /S {stroke} def /F {fill} def");
        self.emit_line("/W {setlinewidth} def /C {setrgbcolor} def /D {setdash} def");
        self.page_no = 0;
        self.clip_open = 0;
        Ok(())
    }

    fn begin_page(&mut self) -> Result<(), DevError> {
        if self.clip_open > 0 {
            self.emit_line("grestore");
            self.clip_open = 0;
        }
        self.page_no += 1;
        self.emit_line(&format!("%%Page: {} {}", self.page_no, self.page_no));
        self.page_started = true;
        Ok(())
    }

    fn submit(&mut self, prims: &[Prim], ctx: &RenderCtx<'_>) {
        if !self.page_started {
            // 未显式 begin_page 时的兜底
            let _ = self.begin_page();
        }
        for p in super::rasterize::expand_for_vector(prims) {
            self.emit_prim(&p, ctx);
        }
    }

    fn present(&mut self) -> Result<(), DevError> {
        // 硬拷贝设备：PGUPDT 只冲洗缓冲
        if let Some(w) = &mut self.w {
            w.flush()?;
        }
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), DevError> {
        if self.clip_open > 0 {
            self.emit_line("grestore");
            self.clip_open = 0;
        }
        self.emit_line("showpage");
        self.page_started = false;
        Ok(())
    }

    fn close(&mut self) -> Result<(), DevError> {
        if self.page_started {
            let _ = self.end_page();
        }
        self.emit_line("%%Trailer");
        self.emit_line(&format!("%%Pages: {}", self.page_no));
        self.emit_line("%%EOF");
        if let Some(w) = &mut self.w {
            w.flush()?;
        }
        Ok(())
    }

    fn checksum(&self) -> u64 {
        0
    }
}

impl PsDriver {
    /// 单色模式下强制黑色前景（白底打印），彩色模式下使用调色板实际颜色。
    #[inline]
    fn ps_rgb(&self, rgb: pgpl_core::color::Rgb) -> (f32, f32, f32) {
        if self.color {
            (
                rgb.r as f32 / 255.0,
                rgb.g as f32 / 255.0,
                rgb.b as f32 / 255.0,
            )
        } else {
            (0.0, 0.0, 0.0)
        }
    }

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
                let (r, g, b) = self.ps_rgb(rgb);
                self.emit("np ");
                for (i, pt) in pts.iter().enumerate() {
                    let (x, y) = self.pt(pt.x, pt.y);
                    self.emit(&format!(
                        "{:.2} {:.2} {} ",
                        x,
                        y,
                        if i == 0 { "m" } else { "l" }
                    ));
                }
                self.emit(&format!(
                    "{:.3} {:.3} {:.3} C {} W ",
                    r,
                    g,
                    b,
                    fmt_width(*width)
                ));
                match style {
                    LineStyle::Solid => self.emit_line("[] 0 D S"),
                    LineStyle::Dash { pat, .. } => {
                        let segs: Vec<String> = pat
                            .iter()
                            .filter(|v| **v > 0.0)
                            .map(|v| format!("{:.2}", v * PT_PER_PX))
                            .collect();
                        self.emit_line(&format!("[{}] 0 D S", segs.join(" ")));
                    }
                }
            }
            Prim::Fill {
                rings,
                color,
                style,
                ..
            } => {
                // expand_for_vector 已把 hatch 展开掉，这里只剩 Solid 填充
                if *style != FillStyle::Solid {
                    return;
                }
                let rgb = ctx.colors.get(*color as i32);
                let (r, g, b) = self.ps_rgb(rgb);
                self.emit("np ");
                for ring in rings {
                    if ring.len() < 3 {
                        continue;
                    }
                    for (i, pt) in ring.iter().enumerate() {
                        let (x, y) = self.pt(pt.x, pt.y);
                        self.emit(&format!(
                            "{:.2} {:.2} {} ",
                            x,
                            y,
                            if i == 0 { "m" } else { "l" }
                        ));
                    }
                    self.emit("cp ");
                }
                self.emit(&format!("{:.3} {:.3} {:.3} C F\n", r, g, b));
            }
            Prim::Image { dst, img, cmap, .. } => {
                self.emit_image(dst, img, cmap);
            }
            Prim::Clip { rect } => match rect {
                Some((x0, y0, x1, y1)) => {
                    if self.clip_open > 0 {
                        self.emit_line("grestore");
                    }
                    let (ax, ay) = self.pt(*x0, *y0);
                    let (bx, by) = self.pt(*x1, *y1);
                    self.emit(&format!(
                            "gsave np {:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l {:.2} {:.2} l cp clip newpath\n",
                            ax, ay, ax, by, bx, by, bx, ay
                        ));
                    self.clip_open += 1;
                }
                None => {
                    if self.clip_open > 0 {
                        self.emit_line("grestore");
                        self.clip_open = 0;
                    }
                }
            },
        }
    }

    /// 索引图像 → Level 2 colorimage（hex RGB 流）。
    fn emit_image(
        &mut self,
        dst: &pgpl_core::geom::Rect,
        img: &pgpl_core::image::Image,
        cmap: &pgpl_core::color::ColorMap,
    ) {
        let r = dst.normalized();
        let (x0, y0, x1, y1) = (r.x0, r.y0, r.x1, r.y1);
        let (wpx, hpx) = (img.w as i32, img.h as i32);
        if wpx <= 0 || hpx <= 0 {
            return;
        }
        // 目标矩形（pt）
        let (ax, ay) = self.pt(x0, y0);
        let (bx, by) = self.pt(x1, y1);
        let (tx, ty) = (ax.min(bx), ay.min(by));
        let (wpt, hpt) = ((bx - ax).abs(), (by - ay).abs());
        let data = img.to_rgb(cmap);
        self.emit("gsave ");
        self.emit(&format!("{:.2} {:.2} translate ", tx, ty));
        self.emit(&format!(
            "{:.4} {:.4} scale ",
            wpt / wpx as f32,
            hpt / hpx as f32
        ));
        // Level 2 彩色图像：每行数据 = 一段 hex，读入 picstr 后交给 colorimage
        self.emit_line(&format!("/picstr {} string def", wpx * 3));
        self.emit_line(&format!(
            "{} {} 8 [{} 0 0 -{} 0 {}]",
            wpx, hpx, wpx, hpx, hpx
        ));
        self.emit("{ currentfile picstr readhexstring pop } false 3 colorimage\n");
        let mut col = 0usize;
        let mut line = String::with_capacity(160);
        for b in &data {
            line.push_str(&format!("{:02X}", b));
            col += 1;
            if col == 78 {
                line.push('\n');
                self.emit(&line);
                line.clear();
                col = 0;
            }
        }
        if !line.is_empty() {
            line.push('\n');
            self.emit(&line);
        }
        self.emit_line("grestore");
    }
}

fn fmt_width(w: f32) -> String {
    format!("{:.2}", (w.max(0.1)) * PT_PER_PX)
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
            page_h: 1100.0,
        }
    }

    #[test]
    fn writes_dsc_with_prims() {
        let dir = std::env::temp_dir().join("pgpl-drivers-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t1.ps");
        let mut d = PsDriver::new(&path, Orient::Portrait, false);
        d.open().unwrap();
        d.begin_page().unwrap();
        d.submit(
            &[
                Prim::Stroke {
                    pts: vec![Pt::new(10.0, 10.0), Pt::new(840.0, 1090.0)],
                    width: 1.5,
                    style: LineStyle::Solid,
                    color: 1,
                },
                Prim::Fill {
                    rings: vec![vec![
                        Pt::new(0.0, 0.0),
                        Pt::new(10.0, 0.0),
                        Pt::new(10.0, 10.0),
                    ]],
                    color: 2,
                    style: FillStyle::Solid,
                    width: 1.0,
                    hatch: (0.0, 0.0, 0.0),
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
        assert!(s.starts_with("%!PS-Adobe-3.0"), "DSC 头");
        assert!(s.contains("%%BoundingBox: 0 0 612 792"), "US Letter");
        assert!(s.contains("%%Page: 1 1"));
        assert!(s.contains("moveto") || s.contains(" m "), "描边落笔");
        assert!(s.contains(" clip "));
        assert!(s.contains("showpage"));
        assert!(s.ends_with("%%EOF\n") || s.contains("%%EOF"));
        // gsave/grestore 平衡
        assert_eq!(
            s.matches("gsave").count(),
            s.matches("grestore").count(),
            "裁剪栈平衡"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn image_emits_colorimage() {
        let dir = std::env::temp_dir().join("pgpl-drivers-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t2.ps");
        let mut d = PsDriver::new(&path, Orient::Landscape, true);
        d.open().unwrap();
        d.begin_page().unwrap();
        let img = Image::from_data(2, 2, vec![1, 2, 3, 4]).unwrap();
        d.submit(
            &[Prim::Image {
                dst: pgpl_core::geom::Rect::new(100.0, 100.0, 300.0, 300.0),
                img: std::sync::Arc::new(img),
                cmap: std::sync::Arc::new(ColorMap::standard(16)),
                smooth: false,
            }],
            &ctx(),
        );
        d.end_page().unwrap();
        d.close().unwrap();
        let s = std::fs::read_to_string(&path).unwrap();
        assert!(s.contains("colorimage"), "图像用 colorimage 输出");
        assert!(s.contains("2 2 8 [2 0 0 -2 0 2]"), "图像矩阵");
        assert!(s.contains("readhexstring"));
        let _ = std::fs::remove_file(&path);
    }
}
