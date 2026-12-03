//! 位图帧缓冲：RGBA8 像素存储、裁剪、像素级操作。
//!
//! 坐标约定：像素坐标，原点在**左上角**，x 向右、y 向下，
//! 整数坐标表示像素角点（像素 i 覆盖 [i, i+1)）。
//! PGPLOT 的 DC 坐标（y 向上）由驱动负责翻转。

use crate::color::Rgb;
use crate::geom::{clamp, Pt, Rect};

/// RGBA8 帧缓冲。
#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// 行主序 RGBA
    pub pixels: Vec<u8>,
    /// 裁剪盒（像素，右上开区间）：(x0, y0, x1, y1)
    clip: Option<(i32, i32, i32, i32)>,
}

impl Frame {
    pub fn new(width: u32, height: u32) -> Frame {
        let w = width.max(1) as usize;
        let h = height.max(1) as usize;
        Frame {
            width: w as u32,
            height: h as u32,
            pixels: vec![0u8; w * h * 4],
            clip: None,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let w = width.max(1) as usize;
        let h = height.max(1) as usize;
        self.width = w as u32;
        self.height = h as u32;
        self.pixels = vec![0u8; w * h * 4];
        self.clip = None;
    }

    /// 用指定颜色清空整个画布（忽略裁剪盒）。
    pub fn clear(&mut self, color: Rgb) {
        for chunk in self.pixels.chunks_exact_mut(4) {
            chunk[0] = color.r;
            chunk[1] = color.g;
            chunk[2] = color.b;
            chunk[3] = 255;
        }
    }

    /// 把整幅画布染成 `color`，保留 alpha（用于「背景色变化时重绘」）。
    pub fn fill_solid(&mut self, color: Rgb) {
        self.clear(color);
    }

    /// 仅填充矩形区域（像素坐标，半开区间）。
    pub fn fill_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Rgb) {
        let (x0, y0, x1, y1) = self.clip_rect(x0, y0, x1, y1);
        for y in y0..y1 {
            for x in x0..x1 {
                self.put(x, y, color, 1.0);
            }
        }
    }

    /// 设置裁剪盒（像素坐标，右上开区间）；`None` 表示不裁剪。
    pub fn set_clip(&mut self, r: Option<(i32, i32, i32, i32)>) {
        self.clip = r;
    }

    pub fn clip(&self) -> Option<(i32, i32, i32, i32)> {
        self.clip
    }

    /// 与当前裁剪盒求交，返回实际可写范围。
    fn clip_rect(&self, x0: i32, y0: i32, x1: i32, y1: i32) -> (i32, i32, i32, i32) {
        let (mut a, mut b, mut c, mut d) = (x0, y0, x1, y1);
        if let Some((cx0, cy0, cx1, cy1)) = self.clip {
            a = a.max(cx0);
            b = b.max(cy0);
            c = c.min(cx1);
            d = d.min(cy1);
        }
        a = a.max(0);
        b = b.max(0);
        c = c.min(self.width as i32);
        d = d.min(self.height as i32);
        (a, b, c, d)
    }

    /// 单点写入（带覆盖率 t 与 alpha 混合）。
    #[inline]
    pub fn put(&mut self, x: i32, y: i32, color: Rgb, t: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        if let Some((cx0, cy0, cx1, cy1)) = self.clip {
            if x < cx0 || y < cy0 || x >= cx1 || y >= cy1 {
                return;
            }
        }
        let t = clamp(t, 0.0, 1.0);
        if t <= 0.0 {
            return;
        }
        let i = ((y as usize) * self.width as usize + x as usize) * 4;
        let d = &mut self.pixels;
        if t >= 1.0 {
            d[i] = color.r;
            d[i + 1] = color.g;
            d[i + 2] = color.b;
            d[i + 3] = 255;
            return;
        }
        let a = t;
        let b = 1.0 - t;
        d[i] = (d[i] as f32 * b + color.r as f32 * a + 0.5) as u8;
        d[i + 1] = (d[i + 1] as f32 * b + color.g as f32 * a + 0.5) as u8;
        d[i + 2] = (d[i + 2] as f32 * b + color.b as f32 * a + 0.5) as u8;
        d[i + 3] = 255;
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32) -> Rgb {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return Rgb::new(0, 0, 0);
        }
        let i = ((y as usize) * self.width as usize + x as usize) * 4;
        Rgb::new(self.pixels[i], self.pixels[i + 1], self.pixels[i + 2])
    }

    /// 画布内像素坐标包围盒判定（供图元快速剔除）。
    pub fn bbox_visible(&self, r: Rect) -> bool {
        let (x0, y0, x1, y1) = match self.clip {
            Some(c) => c,
            None => (0, 0, self.width as i32, self.height as i32),
        };
        let a = r.normalized();
        a.x1 >= x0 as f32 && a.x0 <= x1 as f32 && a.y1 >= y0 as f32 && a.y0 <= y1 as f32
    }

    /// 图像整幅替换（用于远程光栅模式回传）。
    pub fn copy_from(&mut self, other: &Frame) {
        if other.width != self.width || other.height != self.height {
            self.resize(other.width, other.height);
        }
        self.pixels.copy_from_slice(&other.pixels);
    }

    /// 统计：非背景像素数（用于测试断言「确实画了东西」）。
    pub fn count_non_background(&self, bg: Rgb) -> usize {
        let mut n = 0;
        for chunk in self.pixels.chunks_exact(4) {
            if chunk[0] != bg.r || chunk[1] != bg.g || chunk[2] != bg.b {
                n += 1;
            }
        }
        n
    }

    /// 内容校验和（FNV-1a），用于确定性回归测试。
    pub fn checksum(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in &self.pixels {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }

    /// 把 DC 矩形 (0..1) 转为像素矩形（y 翻转），供驱动使用。
    pub fn dc_rect_to_pixels(&self, r: Rect) -> (i32, i32, i32, i32) {
        let w = self.width as f32;
        let h = self.height as f32;
        let x0 = (r.x0.min(r.x1) * w) as i32;
        let x1 = (r.x0.max(r.x1) * w).ceil() as i32;
        // y 向上 → y 向下
        let y0 = ((1.0 - r.y0.max(r.y1)) * h) as i32;
        let y1 = ((1.0 - r.y0.min(r.y1)) * h).ceil() as i32;
        (x0, y0, x1, y1)
    }

    /// 便于测试：返回像素切片的迭代器 (x, y, Rgb)。
    pub fn iter_pixels(&self) -> impl Iterator<Item = (u32, u32, Rgb)> + '_ {
        (0..self.height).flat_map(move |y| {
            (0..self.width).map(move |x| {
                let i = ((y as usize) * self.width as usize + x as usize) * 4;
                (
                    x,
                    y,
                    Rgb::new(self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]),
                )
            })
        })
    }

    /// 求像素中心（用于 Pt 语义转换）。
    pub fn px_center(p: Pt) -> Pt {
        Pt::new(p.x - 0.5, p.y - 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_and_get() {
        let mut f = Frame::new(8, 4);
        f.clear(Rgb::new(10, 20, 30));
        assert_eq!(f.get(0, 0), Rgb::new(10, 20, 30));
        assert_eq!(f.get(7, 3), Rgb::new(10, 20, 30));
        assert_eq!(f.count_non_background(Rgb::new(10, 20, 30)), 0);
    }

    #[test]
    fn blending() {
        let mut f = Frame::new(4, 4);
        f.clear(Rgb::new(0, 0, 0));
        f.put(1, 1, Rgb::new(200, 0, 0), 0.5);
        let c = f.get(1, 1);
        assert!(c.r > 95 && c.r < 105, "got {}", c.r);
        f.put(2, 2, Rgb::new(0, 255, 0), 1.0);
        assert_eq!(f.get(2, 2), Rgb::new(0, 255, 0));
    }

    #[test]
    fn clipping() {
        let mut f = Frame::new(16, 16);
        f.clear(Rgb::new(0, 0, 0));
        f.set_clip(Some((4, 4, 8, 8)));
        f.fill_rect(0, 0, 16, 16, Rgb::new(255, 255, 255));
        assert_eq!(f.count_non_background(Rgb::new(0, 0, 0)), 16);
        assert_eq!(f.get(3, 3), Rgb::new(0, 0, 0));
        assert_eq!(f.get(4, 4), Rgb::new(255, 255, 255));
        f.put(10, 10, Rgb::new(255, 0, 0), 1.0);
        assert_eq!(f.get(10, 10), Rgb::new(0, 0, 0), "裁剪外写入应被忽略");
    }

    #[test]
    fn dc_to_pixels_y_flipped() {
        let f = Frame::new(100, 200);
        let (x0, y0, x1, y1) = f.dc_rect_to_pixels(Rect::new(0.0, 0.0, 1.0, 0.5));
        assert_eq!((x0, y0, x1, y1), (0, 100, 100, 200));
    }
}
