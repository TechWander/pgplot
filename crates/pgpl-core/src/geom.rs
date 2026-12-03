//! 基础几何类型与坐标变换。
//!
//! PGPLOT 使用三级坐标：世界坐标 (WC) → 设备坐标 (DC, 归一化 0..1)
//! → 物理/像素坐标。本模块提供底层数学件，具体 WC→DC 变换由
//! `pgpl-kern` 负责，DC→像素由驱动负责。

use std::ops::{Add, Mul, Sub};

/// 二维点/向量（f32，与 PGPLOT 的 REAL 精度一致）。
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

impl Pt {
    pub const fn new(x: f32, y: f32) -> Self {
        Pt { x, y }
    }
    pub fn dot(self, o: Pt) -> f32 {
        self.x * o.x + self.y * o.y
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn dist(self, o: Pt) -> f32 {
        (self - o).len()
    }
    /// 逆时针旋转 `ang_rad` 弧度。
    pub fn rotate(self, ang_rad: f32) -> Pt {
        let (s, c) = (ang_rad.sin(), ang_rad.cos());
        Pt::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }
}

impl Add for Pt {
    type Output = Pt;
    fn add(self, o: Pt) -> Pt {
        Pt::new(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Pt {
    type Output = Pt;
    fn sub(self, o: Pt) -> Pt {
        Pt::new(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for Pt {
    type Output = Pt;
    fn mul(self, k: f32) -> Pt {
        Pt::new(self.x * k, self.y * k)
    }
}

/// 轴对齐矩形，允许未归一化（即 x1 < x0）。
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub const fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Rect { x0, y0, x1, y1 }
    }
    /// 单位正方形（PGPLOT 的默认 DC 区域）。
    pub const fn unit() -> Self {
        Rect::new(0.0, 0.0, 1.0, 1.0)
    }
    pub fn normalized(self) -> Rect {
        Rect::new(
            self.x0.min(self.x1),
            self.y0.min(self.y1),
            self.x0.max(self.x1),
            self.y0.max(self.y1),
        )
    }
    pub fn w(self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(self) -> f32 {
        self.y1 - self.y0
    }
    pub fn area(self) -> f32 {
        self.normalized().w() * self.normalized().h()
    }
    pub fn contains(self, p: Pt) -> bool {
        let r = self.normalized();
        p.x >= r.x0 && p.x <= r.x1 && p.y >= r.y0 && p.y <= r.y1
    }
    pub fn union(self, o: Rect) -> Rect {
        let (a, b) = (self.normalized(), o.normalized());
        Rect::new(
            a.x0.min(b.x0),
            a.y0.min(b.y0),
            a.x1.max(b.x1),
            a.y1.max(b.y1),
        )
    }
    pub fn intersect(self, o: Rect) -> Option<Rect> {
        let (a, b) = (self.normalized(), o.normalized());
        let r = Rect::new(
            a.x0.max(b.x0),
            a.y0.max(b.y0),
            a.x1.min(b.x1),
            a.y1.min(b.y1),
        );
        if r.x1 > r.x0 && r.y1 > r.y0 {
            Some(r)
        } else {
            None
        }
    }
    pub fn inflate(self, d: f32) -> Rect {
        Rect::new(self.x0 - d, self.y0 - d, self.x1 + d, self.y1 + d)
    }
    /// 在矩形内按 (fx, fy) ∈ [0,1]² 插值。
    pub fn lerp(self, fx: f32, fy: f32) -> Pt {
        Pt::new(self.x0 + self.w() * fx, self.y0 + self.h() * fy)
    }
}

/// 2×3 仿射变换（先缩放/旋转，再平移）。
///
/// `map(p) = (a*x + c*y + e, b*x + d*y + f)`
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Affine {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Default for Affine {
    fn default() -> Self {
        Affine::IDENTITY
    }
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    pub const fn translation(tx: f32, ty: f32) -> Affine {
        Affine {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: tx,
            f: ty,
        }
    }

    pub fn scale(sx: f32, sy: f32) -> Affine {
        Affine {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            e: 0.0,
            f: 0.0,
        }
    }

    pub fn rotation(ang_rad: f32) -> Affine {
        let (s, c) = (ang_rad.sin(), ang_rad.cos());
        Affine {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.0,
            f: 0.0,
        }
    }

    pub fn map(self, p: Pt) -> Pt {
        Pt::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    pub fn map_xy(self, x: f32, y: f32) -> Pt {
        Pt::new(
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// 复合：先应用 `self`，再应用 `o`（即 `o ∘ self`）。
    pub fn then(self, o: Affine) -> Affine {
        Affine {
            a: o.a * self.a + o.c * self.b,
            b: o.b * self.a + o.d * self.b,
            c: o.a * self.c + o.c * self.d,
            d: o.b * self.c + o.d * self.d,
            e: o.a * self.e + o.c * self.f + o.e,
            f: o.b * self.e + o.d * self.f + o.f,
        }
    }

    /// 仅线性部分的行列式（用于面积换算）。
    pub fn det(self) -> f32 {
        self.a * self.d - self.b * self.c
    }

    /// 将矩形变换为其轴对齐外接矩形。
    pub fn map_rect(self, r: Rect) -> Rect {
        let p0 = self.map_xy(r.x0, r.y0);
        let p1 = self.map_xy(r.x1, r.y0);
        let p2 = self.map_xy(r.x0, r.y1);
        let p3 = self.map_xy(r.x1, r.y1);
        let x0 = p0.x.min(p1.x).min(p2.x).min(p3.x);
        let x1 = p0.x.max(p1.x).max(p2.x).max(p3.x);
        let y0 = p0.y.min(p1.y).min(p2.y).min(p3.y);
        let y1 = p0.y.max(p1.y).max(p2.y).max(p3.y);
        Rect::new(x0, y0, x1, y1)
    }
}

/// 折线（点序列），渲染管线的基本载体。
pub type Polyline = Vec<Pt>;

/// 多段折线集合（一个字符/一条虚线可能由多段组成）。
pub type Path = Vec<Polyline>;

pub fn deg2rad(d: f32) -> f32 {
    d * (std::f32::consts::PI / 180.0)
}

pub fn rad2deg(r: f32) -> f32 {
    r * (180.0 / std::f32::consts::PI)
}

/// 数值裁剪到 [lo, hi]。
pub fn clamp(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// 近似相等（用于测试断言）。
pub fn approx(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() <= eps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_ops() {
        let r = Rect::new(1.0, 3.0, 0.0, 2.0).normalized();
        assert_eq!((r.x0, r.y0, r.x1, r.y1), (0.0, 2.0, 1.0, 3.0));
        assert!(r.contains(Pt::new(0.5, 2.5)));
        assert!(r.intersect(Rect::new(0.5, 2.5, 2.0, 4.0)).is_some());
        assert!(r.intersect(Rect::new(2.0, 2.0, 3.0, 3.0)).is_none());
        assert_eq!(r.union(Rect::new(-1.0, -1.0, 1.0, 3.0)).x0, -1.0);
    }

    #[test]
    fn affine_compose() {
        let t = Affine::scale(2.0, 3.0).then(Affine::translation(1.0, 1.0));
        let p = t.map(Pt::new(1.0, 1.0));
        assert!(approx(p.x, 3.0, 1e-6) && approx(p.y, 4.0, 1e-6));
        let rot = Affine::rotation(std::f32::consts::FRAC_PI_2).map(Pt::new(1.0, 0.0));
        assert!(approx(rot.x, 0.0, 1e-6) && approx(rot.y, 1.0, 1e-6));
    }
}
