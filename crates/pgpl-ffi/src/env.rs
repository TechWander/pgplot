//! 视口 / 窗口 / 面板 / 标签（`pgenv`/`pgsvp`/`pgswin`/`pglab`/…）。
//!
//! 对应原版 `pgenv.f`/`pgsvp.f`/`pgvsiz.f`/`pgvstd.f`/`pgswin.f`/
//! `pgqwin.f`/`pgwnad.f`/`pgsubp.f`/`pgqpani.f`/`pgpap.f`/`pglab.f`/
//! `pgmtxt.f`/`pgptxt.f`/`pgqtxt.f`/`pgnote.f`/`pgqvp.f`/`pgqvsz.f`/
//! `pgetxt.f` 的 C 接口。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{c_str, ffi, guard, put_f32, put_i32, sess};

ffi! {
    /// `PGENV(XMIN,XMAX,YMIN,YMAX,JUST,AXIS)`：一步建坐标系并画框。
    pgenv / cpgenv (xmin: f32, xmax: f32, ymin: f32, ymax: f32, just: c_int, axis: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.env(xmin as f64, xmax as f64, ymin as f64, ymax as f64, just, axis);
            }
        })
    }

    /// `PGSVP(XLEFT,XRIGHT,YBOT,YTOP)`：视口（0..1 归一化坐标）。
    pgsvp / cpgsvp (xleft: f32, xright: f32, ybot: f32, ytop: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.svp(xleft, xright, ybot, ytop);
            }
        })
    }

    /// `PGVSIZ(XLEFT,XRIGHT,YBOT,YTOP)`：视口（英寸）。
    pgvsiz / cpgvsiz (xleft: f32, xright: f32, ybot: f32, ytop: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.vsiz(xleft, xright, ybot, ytop);
            }
        })
    }

    /// `PGVSTD`：标准视口。
    pgvstd / cpgvstd () {
        guard(|| {
            if let Some(d) = sess().current_mut() {
                d.vstd();
            }
        })
    }

    /// `PGSWIN(X1,X2,Y1,Y2)`：世界坐标窗口。
    pgswin / cpgswin (x1: f32, x2: f32, y1: f32, y2: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.swin(x1 as f64, x2 as f64, y1 as f64, y2 as f64);
            }
        })
    }

    /// `PGQWIN(X1,X2,Y1,Y2)`：查询世界坐标窗口（输出 `f32`）。
    pgqwin / cpgqwin (x1: *mut f32, x2: *mut f32, y1: *mut f32, y2: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (a, b, c, e) = d.qwin();
                put_f32(x1, a as f32);
                put_f32(x2, b as f32);
                put_f32(y1, c as f32);
                put_f32(y2, e as f32);
            }
        })
    }

    /// `PGWNAD(X1,X2,Y1,Y2)`：窗口并保持纵横比。
    pgwnad / cpgwnad (x1: f32, x2: f32, y1: f32, y2: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.wnad(x1 as f64, x2 as f64, y1 as f64, y2 as f64);
            }
        })
    }

    /// `PGSUBP(NXSUB,NYSUB)`：面板细分。
    pgsubp / cpgsubp (nxsub: c_int, nysub: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.subp(nxsub, nysub);
            }
        })
    }

    /// `PGQSUBP(NX,NY)`：查询面板细分。
    pgqsubp / cpgqsubp (nx: *mut c_int, ny: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (a, b) = d.qsub();
                put_i32(nx, a);
                put_i32(ny, b);
            }
        })
    }

    /// `PGPANI(NXC,NYC)`：面板指针移动。
    pgpani / cpgpani (nxc: c_int, nyc: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.pani(nxc, nyc);
            }
        })
    }

    /// `PGPANL(IX,IY)`：旧式别名（同 `PGPANI`）。
    pgpanl / cpgpanl (ix: c_int, iy: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.pani(ix, iy);
            }
        })
    }

    /// `PGQPAN(NX1,NX2,NY1,NY2)`：查询当前面板。
    pgqpan / cpgqpan (nx1: *mut c_int, nx2: *mut c_int, ny1: *mut c_int, ny2: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (a, b, c, e) = d.qpanel();
                put_i32(nx1, a);
                put_i32(nx2, b);
                put_i32(ny1, c);
                put_i32(ny2, e);
            }
        })
    }

    /// `PGPAP(WIDTH,ASPECT)`：设置视图表面尺寸。
    pgpap / cpgpap (width: f32, aspect: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.pap(width, aspect);
            }
        })
    }

    /// `PGQPAP(WIDTH,ASPECT)`：查询视图表面尺寸。
    pgqpap / cpgqpap (width: *mut f32, aspect: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (w, a) = d.qpap();
                put_f32(width, w);
                put_f32(aspect, a);
            }
        })
    }

    /// `PGQVP(UNITS,X1,X2,Y1,Y2)`：查询当前视口（相对当前面板）。
    ///
    /// `units`：`0`=归一化、`1`=英寸、`2`=毫米、`3`=像素。
    pgqvp / cpgqvp (units: c_int, x1: *mut f32, x2: *mut f32, y1: *mut f32, y2: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (a, b, c, e) = d.qvp_units(units);
                put_f32(x1, a as f32);
                put_f32(x2, b as f32);
                put_f32(y1, c as f32);
                put_f32(y2, e as f32);
            }
        })
    }

    /// `PGQVSZ(UNITS,X1,X2,Y1,Y2)`：查询视口（相对视图表面原点）。
    pgqvsz / cpgqvsz (units: c_int, x1: *mut f32, x2: *mut f32, y1: *mut f32, y2: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (a, b, c, e) = d.qvsz_units(units);
                put_f32(x1, a as f32);
                put_f32(x2, b as f32);
                put_f32(y1, c as f32);
                put_f32(y2, e as f32);
            }
        })
    }

    /// `PGSCRL(DX,DY)`：滚动画面并同步平移世界窗口。
    pgscrl / cpgscrl (dx: f32, dy: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.scrl(dx as f64, dy as f64);
            }
        })
    }

    /// `PGETXT`：擦除显示终端上叠加的文字（多数设备为空操作）。
    pgetxt / cpgetxt () {
        guard(|| {
            if let Some(d) = sess().current_mut() {
                d.etxt();
            }
        })
    }

    /// `PGLAB(XLAB,YLAB,TOP)`：设置并绘制坐标轴标签。
    pglab / cpglab (xlab: *const c_char, ylab: *const c_char, toplab: *const c_char) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.set_labels(&c_str(xlab), &c_str(ylab), &c_str(toplab));
                d.draw_labels();
            }
        })
    }

    /// `PGMTXT(SIDE,DISP,COORD,JUST,TEXT)`：边界相对文本。
    pgmtxt / cpgmtxt (side: *const c_char, disp: f32, coord: f32, just: f32, text: *const c_char) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.mtxt(&c_str(side), disp, coord, just, &c_str(text));
            }
        })
    }

    /// `PGPTXT(X,Y,ANGLE,FJUST,TEXT)`：精确位置文本。
    pgptxt / cpgptxt (x: f32, y: f32, angle: f32, fjust: f32, text: *const c_char) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.ptxt(x as f64, y as f64, angle, fjust, &c_str(text));
            }
        })
    }

    /// `PGQTXT(X,Y,ANGLE,FJUST,TEXT,XARR,YARR)`：查询文本外接四角。
    pgqtxt / cpgqtxt (
        x: f32, y: f32, angle: f32, fjust: f32, text: *const c_char,
        xarr: *mut f32, yarr: *mut f32,
    ) {
        guard(move || {
            if let Some(d) = sess().current() {
                let r = d.qtext(x as f64, y as f64, angle, fjust, &c_str(text));
                // 原版按 (x1,y1),(x2,y2),(x3,y3),(x4,y4) 四角输出
                let corners = [
                    (r.x0, r.y0),
                    (r.x1, r.y0),
                    (r.x1, r.y1),
                    (r.x0, r.y1),
                ];
                for (i, (cx, cy)) in corners.iter().enumerate() {
                    put_f32(unsafe { xarr.add(i) }, *cx);
                    put_f32(unsafe { yarr.add(i) }, *cy);
                }
            }
        })
    }

    /// `PGNOTE(X,Y,TEXT)`：无名注释（固定对齐）。
    ///
    /// 原版 C 接口未导出此例程（Fortran 专用），保留以便移植。
    pgnote / cpgnote (x: f32, y: f32, text: *const c_char) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.note(x, y, &c_str(text));
            }
        })
    }

    /// `PGVASP(XLEFT,XRIGHT,YBOT,YTOP)`：视口（保持纵横比语义）。
    ///
    /// 原版 C 接口未导出此例程（Fortran 专用），保留以便移植。
    pgvasp / cpgvasp (xleft: f32, xright: f32, ybot: f32, ytop: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.vpas(xleft, xright, ybot, ytop);
            }
        })
    }
}
