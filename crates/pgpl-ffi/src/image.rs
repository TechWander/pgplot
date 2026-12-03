//! 图像与等值线（`pgcons`/`pgcont`/`pgimag`/`pggray`/`pgvect`/…）。
//!
//! 对应原版 `pgcons.f`/`pgconb.f`/`pgconf.f`/`pgconl.f`/`pgcont.f`/
//! `pggray.f`/`pgimag.f`/`pgvect.f`/`pgpixl.f`/`pgwedg.f`/`pghi2d.f` 的
//! C 接口。`TR`（坐标变换矩阵）按原版约定传 `float tr[6]`，边界处转
//! 内核的 `[f64; 6]`。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{c_str, f32_to_f64, ffi, guard, i32s, sess, tr6};

ffi! {
    /// `PGCONS(A,IDIM,JDIM,I1,I2,J1,J2,C,NC,TR)`：逐单元等值线。
    #[allow(clippy::too_many_arguments)]
    pgcons / cpgcons (
        a: *const f32, idim: c_int, jdim: c_int, i1: c_int, i2: c_int,
        j1: c_int, j2: c_int, c: *const f32, nc: c_int, tr: *const f32,
    ) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.cons(crate::f32s(a, idim * jdim), idim, jdim, i1, i2, j1, j2, crate::f32s(c, nc), nc, &tr6(tr));
            }
        })
    }

    /// `PGCONB(A,IDIM,JDIM,I1,I2,J1,J2,C,NC,TR,BLANK)`：带空白值的
    /// 逐单元等值线。
    #[allow(clippy::too_many_arguments)]
    pgconb / cpgconb (
        a: *const f32, idim: c_int, jdim: c_int, i1: c_int, i2: c_int,
        j1: c_int, j2: c_int, c: *const f32, nc: c_int, tr: *const f32, blank: f32,
    ) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.conb(crate::f32s(a, idim * jdim), idim, jdim, i1, i2, j1, j2, crate::f32s(c, nc), nc, &tr6(tr), blank);
            }
        })
    }

    /// `PGCONF(A,IDIM,JDIM,I1,I2,J1,J2,C1,C2,TR)`：区域填充等值线。
    #[allow(clippy::too_many_arguments)]
    pgconf / cpgconf (
        a: *const f32, idim: c_int, jdim: c_int, i1: c_int, i2: c_int,
        j1: c_int, j2: c_int, c1: f32, c2: f32, tr: *const f32,
    ) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.conf(crate::f32s(a, idim * jdim), idim, jdim, i1, i2, j1, j2, c1, c2, &tr6(tr));
            }
        })
    }

    /// `PGCONL(A,IDIM,JDIM,I1,I2,J1,J2,C,TR,LABEL,INTVAL,MININT)`：
    /// 带行内标注的等值线。
    #[allow(clippy::too_many_arguments)]
    pgconl / cpgconl (
        a: *const f32, idim: c_int, jdim: c_int, i1: c_int, i2: c_int,
        j1: c_int, j2: c_int, c: f32, tr: *const f32,
        label: *const c_char, intval: c_int, minint: c_int,
    ) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.conl(crate::f32s(a, idim * jdim), idim, jdim, i1, i2, j1, j2, c, &tr6(tr), &c_str(label), intval, minint);
            }
        })
    }

    /// `PGCONT(A,IDIM,JDIM,I1,I2,J1,J2,C,NC,TR)`：等值线（连续跟踪，
    /// 线型按正负自动切换；`NC<0` 沿用当前线型）。
    #[allow(clippy::too_many_arguments)]
    pgcont / cpgcont (
        a: *const f32, idim: c_int, jdim: c_int, i1: c_int, i2: c_int,
        j1: c_int, j2: c_int, c: *const f32, nc: c_int, tr: *const f32,
    ) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.cont(crate::f32s(a, idim * jdim), idim, jdim, i1, i2, j1, j2, crate::f32s(c, nc), nc, &tr6(tr));
            }
        })
    }

    /// `PGVECT(A,B,IDIM,JDIM,I1,I2,J1,J2,C,NC,TR,BLANK)`：矢量场。
    #[allow(clippy::too_many_arguments)]
    pgvect / cpgvect (
        a: *const f32, b: *const f32, idim: c_int, jdim: c_int, i1: c_int, i2: c_int,
        j1: c_int, j2: c_int, c: f32, nc: c_int, tr: *const f32, blank: f32,
    ) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.vect(
                    crate::f32s(a, idim * jdim), crate::f32s(b, idim * jdim),
                    idim, jdim, i1, i2, j1, j2, c, nc, &tr6(tr), blank,
                );
            }
        })
    }

    /// `PGIMAG(A,IDIM,JDIM,I1,I2,J1,J2,A1,A2,TR)`：伪彩色图像。
    #[allow(clippy::too_many_arguments)]
    pgimag / cpgimag (
        a: *const f32, idim: c_int, jdim: c_int, i1: c_int, i2: c_int,
        j1: c_int, j2: c_int, a1: f32, a2: f32, tr: *const f32,
    ) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.imag(crate::f32s(a, idim * jdim), idim, jdim, i1, i2, j1, j2, a1, a2, &tr6(tr));
            }
        })
    }

    /// `PGGRAY(A,IDIM,JDIM,I1,I2,J1,J2,FG,BG,TR)`：灰度图像。
    #[allow(clippy::too_many_arguments)]
    pggray / cpggray (
        a: *const f32, idim: c_int, jdim: c_int, i1: c_int, i2: c_int,
        j1: c_int, j2: c_int, fg: f32, bg: f32, tr: *const f32,
    ) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.gray(crate::f32s(a, idim * jdim), idim, jdim, i1, i2, j1, j2, fg, bg, &tr6(tr));
            }
        })
    }

    /// `PGPIXL(IA,IDIM,JDIM,I1,I2,J1,J2,X1,X2,Y1,Y2)`：像素矩形
    /// （`IA` 为色索引，原版 C 包装按 `int` 数组传入、内核按 `i16`）。
    #[allow(clippy::too_many_arguments)]
    pgpixl / cpgpixl (
        ia: *const c_int, idim: c_int, jdim: c_int, i1: c_int, i2: c_int,
        j1: c_int, j2: c_int, x1: f32, x2: f32, y1: f32, y2: f32,
    ) {
        guard(move || {
            let n = idim.saturating_mul(jdim);
            let v: Vec<i16> = i32s(ia, n).iter().map(|x| *x as i16).collect();
            if let Some(d) = sess().current_mut() {
                d.pixl(
                    &v, idim as usize, jdim as usize,
                    i1.max(0) as usize, i2.max(0) as usize,
                    j1.max(0) as usize, j2.max(0) as usize,
                    x1 as f64, x2 as f64, y1 as f64, y2 as f64,
                );
            }
        })
    }

    /// `PGWEDG(SIDE,DISP,WIDTH,FG,BG,LABEL)`：色标条。
    pgwedg / cpgwedg (side: *const c_char, disp: f32, width: f32, fg: f32, bg: f32, label: *const c_char) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.wedg(fg, bg, &c_str(side), width, disp, &c_str(label));
            }
        })
    }

    /// `PGHI2D(DATA,NXV,NYV,IX1,IX2,IY1,IY2,X,IOFF,BIAS,CENTER,YLIMS)`：
    /// 折线剖面图。`YLIMS` 原版输出每列高度范围；内核未导出该中间量，
    /// 本实现不写入（调用方可传 NULL）。
    #[allow(clippy::too_many_arguments)]
    pghi2d / cpghi2d (
        data: *const f32, nxv: c_int, nyv: c_int, ix1: c_int, ix2: c_int,
        iy1: c_int, iy2: c_int, x: *const f32, ioff: c_int,
        bias: f32, center: c_int, ylims: *mut f32,
    ) {
        guard(move || {
            let _ = ylims;
            let n = nxv.saturating_mul(nyv);
            let xv: Vec<f64> = f32_to_f64(x, nxv);
            if let Some(d) = sess().current_mut() {
                d.hi2d(
                    crate::f32s(data, n), nxv, nyv, ix1, ix2, iy1, iy2,
                    &xv, ioff, bias as f64, center != 0,
                );
            }
        })
    }
}
