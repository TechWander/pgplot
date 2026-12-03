//! 索引图像：PGGRAY / PGIMAG / PGPIXL 的数据载体与采样器。
//!
//! PGPLOT 的灰度/图像原语最终都是「索引 → 颜色表」的映射，因此这里
//! 保存索引值而不是 RGB，颜色表由 [`ColorMap`] 在采样时提供，从而
//! 允许 `PGSCR` 改表后图像随之变化（与原版行为一致）。
//!
//! 坐标约定：`fx`/`fy` 为**像素中心**坐标（像素 i 覆盖 [i-0.5, i+0.5)），
//! 与 [`crate::raster::draw_indexed`] 的采样网格一致。

use crate::color::{ColorMap, Rgb};

/// 8 位索引图像。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    /// 行主序索引值
    pub data: Vec<u8>,
}

impl Image {
    /// 全零（索引 0）图像。
    pub fn new(w: usize, h: usize) -> Image {
        Image {
            w,
            h,
            data: vec![0u8; w * h],
        }
    }

    pub fn with_fill(w: usize, h: usize, v: u8) -> Image {
        Image {
            w,
            h,
            data: vec![v; w * h],
        }
    }

    /// 从行主序数据构造；长度不符返回 `None`。
    pub fn from_data(w: usize, h: usize, data: Vec<u8>) -> Option<Image> {
        if data.len() != w * h {
            return None;
        }
        Some(Image { w, h, data })
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> u8 {
        if x < self.w && y < self.h {
            self.data[y * self.w + x]
        } else {
            0
        }
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, v: u8) {
        if x < self.w && y < self.h {
            let i = y * self.w + x;
            self.data[i] = v;
        }
    }

    /// 把 `f32` 数组（PGGRAY 的 Z 矩阵）线性映射到 `lo..=hi` 索引。
    ///
    /// `vmin`/`vmax` 为数据范围；超出范围的样本被截断（PGPLOT 语义）。
    pub fn from_floats(
        w: usize,
        h: usize,
        vals: &[f32],
        vmin: f32,
        vmax: f32,
        lo: i32,
        hi: i32,
    ) -> Image {
        let span = (vmax - vmin).abs().max(1e-20);
        let (a, b) = (lo.min(hi), lo.max(hi));
        let mut data = vec![0u8; w * h];
        for (dst, &v) in data.iter_mut().zip(vals.iter()) {
            let t = ((v - vmin) / span).clamp(0.0, 1.0);
            *dst = (a as f32 + t * (b - a) as f32).round().clamp(0.0, 255.0) as u8;
        }
        Image { w, h, data }
    }

    /// 最近邻采样（越界返回索引 0 的颜色，与 PGPLOT 的留白一致）。
    #[inline]
    pub fn sample_nearest(&self, fx: f32, fy: f32, map: &ColorMap) -> Rgb {
        let x = fx.round() as i64;
        let y = fy.round() as i64;
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            return map.get(0);
        }
        map.get(self.data[y as usize * self.w + x as usize] as i32)
    }

    /// 双线性采样。
    ///
    /// 先在**索引空间**插值再查表：对灰度斜坡表这等价于在 RGB 空间插值，
    /// 同时避免对非单调色表产生无意义的颜色混合。
    #[inline]
    pub fn sample_bilinear(&self, fx: f32, fy: f32, map: &ColorMap) -> Rgb {
        let x0 = fx.floor() as i64;
        let y0 = fy.floor() as i64;
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let at = |xi: i64, yi: i64| -> f32 {
            if xi < 0 || yi < 0 || xi >= self.w as i64 || yi >= self.h as i64 {
                0.0
            } else {
                self.data[yi as usize * self.w + xi as usize] as f32
            }
        };
        let v00 = at(x0, y0);
        let v10 = at(x0 + 1, y0);
        let v01 = at(x0, y0 + 1);
        let v11 = at(x0 + 1, y0 + 1);
        let top = v00 + (v10 - v00) * tx;
        let bot = v01 + (v11 - v01) * tx;
        let v = top + (bot - top) * ty;
        map.get(v.round() as i32)
    }

    /// 直接展开为 RGB8（行主序，3 字节/像素），供 PNG/PPM 编码使用。
    pub fn to_rgb(&self, map: &ColorMap) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h * 3);
        for &v in &self.data {
            let c = map.get(v as i32);
            out.push(c.r);
            out.push(c.g);
            out.push(c.b);
        }
        out
    }

    /// 直接展开为 RGBA8。
    pub fn to_rgba(&self, map: &ColorMap) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.w * self.h * 4);
        for &v in &self.data {
            let c = map.get(v as i32);
            out.push(c.r);
            out.push(c.g);
            out.push(c.b);
            out.push(255);
        }
        out
    }

    /// 水平/垂直翻转（PGPLOT 的图像行序与位图行序相反时使用）。
    pub fn flip_y(&mut self) {
        let w = self.w;
        for y in 0..self.h / 2 {
            for x in 0..w {
                let a = y * w + x;
                let b = (self.h - 1 - y) * w + x;
                self.data.swap(a, b);
            }
        }
    }
}

/// 24 位真彩图像（远程光栅回传、PNG 解码结果使用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbImage {
    pub w: usize,
    pub h: usize,
    /// 行主序 RGBA
    pub data: Vec<u8>,
}

impl RgbImage {
    pub fn new(w: usize, h: usize, fill: Rgb) -> RgbImage {
        let mut data = vec![0u8; w * h * 4];
        for chunk in data.chunks_exact_mut(4) {
            chunk[0] = fill.r;
            chunk[1] = fill.g;
            chunk[2] = fill.b;
            chunk[3] = 255;
        }
        RgbImage { w, h, data }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> Rgb {
        let i = (y * self.w + x) * 4;
        Rgb::new(self.data[i], self.data[i + 1], self.data[i + 2])
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, c: Rgb) {
        let i = (y * self.w + x) * 4;
        self.data[i] = c.r;
        self.data[i + 1] = c.g;
        self.data[i + 2] = c.b;
        self.data[i + 3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::ColorMap;

    fn map() -> ColorMap {
        let mut m = ColorMap::standard(16);
        m.grey_ramp(8, 15);
        m
    }

    #[test]
    fn from_data_length_check() {
        assert!(Image::from_data(2, 2, vec![0u8; 3]).is_none());
        assert!(Image::from_data(2, 2, vec![0u8; 4]).is_some());
    }

    #[test]
    fn nearest_and_oob() {
        let m = map();
        let img = Image::from_data(2, 2, vec![2, 3, 4, 5]).unwrap();
        assert_eq!(img.sample_nearest(0.2, 0.2, &m), m.get(2));
        assert_eq!(img.sample_nearest(0.7, 0.2, &m), m.get(3));
        assert_eq!(img.sample_nearest(0.2, 0.7, &m), m.get(4));
        assert_eq!(img.sample_nearest(0.7, 0.7, &m), m.get(5));
        // 越界 → 索引 0
        assert_eq!(img.sample_nearest(-1.0, 0.0, &m), m.get(0));
        assert_eq!(img.sample_nearest(2.0, 0.0, &m), m.get(0));
    }

    #[test]
    fn bilinear_midpoint() {
        let m = map();
        let img = Image::from_data(2, 2, vec![0, 0, 8, 8]).unwrap();
        // fy=0.5 位于两行中心之间 → 索引 4
        assert_eq!(img.sample_bilinear(0.0, 0.5, &m), m.get(4));
        // 行内插值
        let img2 = Image::from_data(2, 1, vec![0, 8]).unwrap();
        assert_eq!(img2.sample_bilinear(0.5, 0.0, &m), m.get(4));
        // 角点退化为最近邻
        assert_eq!(img2.sample_bilinear(0.0, 0.0, &m), m.get(0));
    }

    #[test]
    fn floats_to_indices() {
        let m = map();
        let img = Image::from_floats(4, 1, &[0.0, 5.0, 10.0, -3.0], 0.0, 10.0, 0, 10);
        assert_eq!(img.data, vec![0, 5, 10, 0]);
        assert_eq!(img.get(2, 0), 10);
        assert_eq!(img.to_rgb(&m).len(), 12);
    }

    #[test]
    fn flip_y_rows() {
        let mut img = Image::from_data(2, 2, vec![1, 2, 3, 4]).unwrap();
        img.flip_y();
        assert_eq!(img.data, vec![3, 4, 1, 2]);
    }
}
