//! PPM ( Portable Pixmap, P6 二进制 ) 光栅文件驱动。
//!
//! 原版 PGPLOT 5.2 没有独立 PPM 驱动 ( 它有 `/MNOP` 之类的老式格式 )，
//! 这里按任务要求补齐：规格与 [`super::png::PngDriver`] 一致
//! ( 850×680 @ 85 dpi )，输出无压缩 P6，便于管道式处理
//! ( `pgplot.ppm | pnmtops` 等经典用法 )。

use std::path::PathBuf;

use pgpl_core::color::Rgb;
use pgpl_core::frame::Frame;
use pgpl_kern::driver::{Caps, DevError, Driver, Prim, RenderCtx};

/// PPM 硬拷贝驱动。
pub struct PpmDriver {
    file: PathBuf,
    fr: Frame,
    inited: bool,
    page_no: u32,
}

impl PpmDriver {
    /// 以输出文件路径构造（缺省 `pgplot.ppm`）。
    pub fn new(file: impl Into<PathBuf>) -> PpmDriver {
        PpmDriver {
            file: file.into(),
            fr: Frame::new(0, 0),
            inited: false,
            page_no: 0,
        }
    }

    /// 页面像素尺寸（与 PNG 驱动一致）。
    pub const PAGE: (u32, u32) = (850, 680);
    /// 页面分辨率（像素/英寸）。
    pub const DPI: f32 = 85.0;

    /// 已写出的页数（测试/统计用）。
    pub fn pages(&self) -> u32 {
        self.page_no
    }
}

impl Driver for PpmDriver {
    fn name(&self) -> &str {
        "PPM"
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
        self.fr = Frame::new(Self::PAGE.0, Self::PAGE.1);
        self.inited = false;
        Ok(())
    }

    fn begin_page(&mut self) -> Result<(), DevError> {
        self.fr.resize(Self::PAGE.0, Self::PAGE.1);
        self.inited = false;
        Ok(())
    }

    fn submit(&mut self, prims: &[Prim], ctx: &RenderCtx<'_>) {
        if !self.inited {
            self.fr.clear(ctx.bg);
            self.inited = true;
        }
        super::rasterize::render(&mut self.fr, prims, ctx);
    }

    fn end_page(&mut self) -> Result<(), DevError> {
        self.present()
    }

    fn present(&mut self) -> Result<(), DevError> {
        if !self.inited {
            self.fr.clear(Rgb { r: 0, g: 0, b: 0 });
            self.inited = true;
        }
        // P6：头 + 行主序 RGB ( 丢弃 alpha 通道 )
        let (w, h) = (self.fr.width, self.fr.height);
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        out.reserve(w as usize * h as usize * 3);
        for px in self.fr.pixels.chunks_exact(4) {
            out.push(px[0]);
            out.push(px[1]);
            out.push(px[2]);
        }
        std::fs::write(&self.file, out)?;
        self.page_no += 1;
        Ok(())
    }

    fn checksum(&self) -> u64 {
        self.fr.checksum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pgpl_core::color::ColorMap;
    use pgpl_core::geom::Pt;

    fn ctx() -> RenderCtx<'static> {
        let cmap: &'static ColorMap = Box::leak(Box::new(ColorMap::standard(16)));
        RenderCtx {
            colors: cmap,
            bg: Rgb::new(255, 255, 255),
            page_h: 680.0,
        }
    }

    #[test]
    fn writes_valid_p6() {
        let dir = std::env::temp_dir().join("pgpl-drivers-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t1.ppm");
        let mut d = PpmDriver::new(&path);
        d.open().unwrap();
        d.begin_page().unwrap();
        // 白底上画一条线
        d.submit(
            &[Prim::Stroke {
                pts: vec![Pt::new(10.0, 10.0), Pt::new(840.0, 670.0)],
                width: 2.0,
                style: pgpl_kern::driver::LineStyle::Solid,
                color: 1,
            }],
            &ctx(),
        );
        d.end_page().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let header_end: usize = {
            let s = &bytes[..40];
            s.windows(4)
                .position(|w| w == b"255\n")
                .map(|p| p + 4)
                .unwrap()
        };
        let header = std::str::from_utf8(&bytes[..header_end]).unwrap();
        assert!(
            header.starts_with("P6\n850 680\n255\n"),
            "P6 头: {header:?}"
        );
        assert_eq!(bytes.len(), header_end + 850 * 680 * 3, "像素数据字节数");
        assert_eq!(d.pages(), 1);
        let _ = std::fs::remove_file(&path);
    }
}
