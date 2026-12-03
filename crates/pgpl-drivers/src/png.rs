//! PNG 光栅文件驱动，对应原版 `gdriver` 目录的 `pngdriver`。
//!
//! 忠实采用原版规格：页面 850×680 像素、85 dpi（约 10×8 英寸横向）。
//! 每个 `end_page`/`present` 都把当前帧编码为 PNG 覆盖写出（原版行为：
//! 一文件一页，多页时同一名被覆盖；多页存档用元文件或按页命名驱动）。

use std::path::PathBuf;

use pgpl_core::color::Rgb;
use pgpl_core::frame::Frame;
use pgpl_core::png;
use pgpl_kern::driver::{Caps, DevError, Driver, Prim, RenderCtx};

/// PNG 硬拷贝驱动。
pub struct PngDriver {
    file: PathBuf,
    fr: Frame,
    inited: bool,
    page_no: u32,
}

impl PngDriver {
    /// 以输出文件路径构造（`PGOPEN` 规格里 `/` 前的部分；缺省 `pgplot.png`）。
    pub fn new(file: impl Into<PathBuf>) -> PngDriver {
        PngDriver {
            file: file.into(),
            fr: Frame::new(0, 0),
            inited: false,
            page_no: 0,
        }
    }

    /// 页面像素尺寸（原版 pngdriver 常量）。
    pub const PAGE: (u32, u32) = (850, 680);
    /// 页面分辨率（像素/英寸）。
    pub const DPI: f32 = 85.0;

    /// 已写出的页数（测试/统计用）。
    pub fn pages(&self) -> u32 {
        self.page_no
    }
}

impl Driver for PngDriver {
    fn name(&self) -> &str {
        "PNG"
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
        // 先探测可写性，给出与原版 GROPEN 类似的打开失败路径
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
            // 空页也要有背景色 ( 未收到 submit 时用索引 0 默认黑兜底 )
            self.fr.clear(Rgb { r: 0, g: 0, b: 0 });
            self.inited = true;
        }
        let bytes = png::encode_frame(&self.fr);
        std::fs::write(&self.file, bytes)?;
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
            bg: pgpl_core::color::Rgb::new(0, 0, 0),
            page_h: 680.0,
        }
    }

    #[test]
    fn writes_valid_png() {
        let dir = std::env::temp_dir().join("pgpl-drivers-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t1.png");
        let mut d = PngDriver::new(&path);
        d.open().unwrap();
        d.begin_page().unwrap();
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
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG 魔数");
        // IHDR 宽高
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        assert_eq!((w, h), (850, 680));
        assert!(d.checksum() != 0);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn open_rejects_missing_dir() {
        let mut d = PngDriver::new("/nonexistent-dir-xyz/a.png");
        assert!(matches!(d.open(), Err(DevError::Open(_))));
    }
}
