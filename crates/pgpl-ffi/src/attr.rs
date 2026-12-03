//! 线型 / 线宽 / 颜色 / 字体属性（`pgsci`/`pgslw`/`pgsls`/`pgsch`/…）。
//!
//! 对应原版 `pgsci.f`/`pgqci.f`/`pgslw.f`/`pgqlw.f`/`pgsls.f`/`pgqls.f`/
//! `pgsch.f`/`pgqch.f`/`pgscf.f`/`pgqcf.f`/`pgsfs.f`/`pgqfs.f`/`pgshs.f`/
//! `pgqhs.f`/`pgsah.f`/`pgqah.f`/`pgscir.f`/`pgqcir.f`/`pgstbg.f`/
//! `pgqtbg.f`/`pgscr.f`/`pgqcr.f`/`pgqcol.f`/`pgshls.f`/`pgscrn.f`/
//! `pgsitf.f`/`pgqitf.f`/`pgsclp.f`/`pgqclp.f`/`pgctab.f` 的 C 接口。
//! 查询例程一律 `void` + 输出指针（与原版 `cpgplot.h` 一致）。

use std::ffi::c_char;
use std::ffi::c_int;

use crate::{c_str, f32s, ffi, guard, put_f32, put_i32, sess};

ffi! {
    /// `PGSCI(CI)`：设置颜色索引。
    pgsci / cpgsci (ci: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.sci(ci);
            }
        })
    }

    /// `PGQCI(CI)`：查询颜色索引。
    pgqci / cpgqci (ci: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                put_i32(ci, d.qci());
            }
        })
    }

    /// `PGSLW(LW)`：设置线宽。
    pgslw / cpgslw (lw: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.slw(lw);
            }
        })
    }

    /// `PGQLW(LW)`：查询线宽。
    pgqlw / cpgqlw (lw: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                put_i32(lw, d.qlw());
            }
        })
    }

    /// `PGSLS(LS)`：设置线型。
    pgsls / cpgsls (ls: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.sls(ls);
            }
        })
    }

    /// `PGQLS(LS)`：查询线型。
    pgqls / cpgqls (ls: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                put_i32(ls, d.qls());
            }
        })
    }

    /// `PGSCH(SIZE)`：设置字符高。
    pgsch / cpgsch (size: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.sch(size);
            }
        })
    }

    /// `PGQCH(SIZE)`：查询字符高。
    pgqch / cpgqch (size: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                put_f32(size, d.qch());
            }
        })
    }

    /// `PGSCF(FONT)`：设置字体。
    pgscf / cpgscf (font: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.scf(font);
            }
        })
    }

    /// `PGQCF(FONT)`：查询字体。
    pgqcf / cpgqcf (font: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                put_i32(font, d.qcf());
            }
        })
    }

    /// `PGSFS(FS)`：设置填充样式。
    pgsfs / cpgsfs (fs: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.sfs(fs);
            }
        })
    }

    /// `PGQFS(FS)`：查询填充样式。
    pgqfs / cpgqfs (fs: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                put_i32(fs, d.qfs());
            }
        })
    }

    /// `PGSHS(ANGLE,SEPN,PHASE)`：设置阴影线参数。
    pgshs / cpgshs (angle: f32, sepn: f32, phase: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.shs(angle, sepn, phase);
            }
        })
    }

    /// `PGQHS(ANGLE,SEPN,PHASE)`：查询阴影线参数。
    pgqhs / cpgqhs (angle: *mut f32, sepn: *mut f32, phase: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (a, s, p) = d.qhs();
                put_f32(angle, a);
                put_f32(sepn, s);
                put_f32(phase, p);
            }
        })
    }

    /// `PGSAH(FS,ANG,BARB)`：设置箭头样式。
    pgsah / cpgsah (fs: c_int, ang: f32, barb: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.sah(fs, ang, barb);
            }
        })
    }

    /// `PGQAH(FS,ANG,BARB)`：查询箭头样式。
    pgqah / cpgqah (fs: *mut c_int, ang: *mut f32, barb: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (f, a, b) = d.qah();
                put_i32(fs, f);
                put_f32(ang, a);
                put_f32(barb, b);
            }
        })
    }

    /// `PGSCIR(LO,HI)`：限制可写颜色索引范围。
    pgscir / cpgscir (lo: c_int, hi: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.scir(lo, hi);
            }
        })
    }

    /// `PGQCIR(LO,HI)`：查询可写颜色索引范围。
    pgqcir / cpgqcir (lo: *mut c_int, hi: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (a, b) = d.qcir();
                put_i32(lo, a);
                put_i32(hi, b);
            }
        })
    }

    /// `PGSTBG(CI)`：设置文本/标记背景色。
    pgstbg / cpgstbg (tbci: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.stbg(tbci);
            }
        })
    }

    /// `PGQTBG(TBCI)`：查询文本/标记背景色。
    pgqtbg / cpgqtbg (tbci: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                put_i32(tbci, d.qtbg());
            }
        })
    }

    /// `PGSCLP(STATE)`：开关视口裁剪。
    pgsclp / cpgsclp (state: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.clip(state != 0);
            }
        })
    }

    /// `PGQCLP(STATE)`：查询视口裁剪开关。
    pgqclp / cpgqclp (state: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                put_i32(state, d.qclip() as c_int);
            }
        })
    }

    /// `PGSCR(CI,CR,CG,CB)`：设置颜色索引的 RGB（0..1）。
    pgscr / cpgscr (ci: c_int, cr: f32, cg: f32, cb: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.scr(ci, cr, cg, cb);
            }
        })
    }

    /// `PGQCR(CI,CR,CG,CB)`：查询颜色索引 `CI` 的 RGB（0..1）。
    pgqcr / cpgqcr (ci: c_int, cr: *mut f32, cg: *mut f32, cb: *mut f32) {
        guard(move || {
            if let Some(d) = sess().current() {
                if let Some((r, g, b)) = d.qtcol(ci) {
                    put_f32(cr, r);
                    put_f32(cg, g);
                    put_f32(cb, b);
                }
            }
        })
    }

    /// `PGQCOL(CI1,CI2)`：查询色表容量与可写范围。
    pgqcol / cpgqcol (ci1: *mut c_int, ci2: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                let (a, b) = d.qcol();
                put_i32(ci1, a);
                put_i32(ci2, b);
            }
        })
    }

    /// `PGSHLS(CI,CH,CL,CS)`：用 HLS 设置颜色索引。
    pgshls / cpgshls (ci: c_int, ch: f32, cl: f32, cs: f32) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.shls(ci, ch, cl, cs);
            }
        })
    }

    /// `PGSCRN(CI,NAME,IER)`：按颜色名设置索引；成功 `IER=1`。
    pgscrn / cpgscrn (ci: c_int, name: *const c_char, ier: *mut c_int) {
        guard(move || {
            let ok = match sess().current_mut() {
                Some(d) => d.scrn(&c_str(name), ci),
                None => false,
            };
            put_i32(ier, ok as c_int);
        })
    }

    /// `PGSITF(ITF)`：设置图像传递函数（0 线性、1 平方、2 开方、3 log）。
    pgsitf / cpgsitf (itf: c_int) {
        guard(move || {
            if let Some(d) = sess().current_mut() {
                d.sitf(itf);
            }
        })
    }

    /// `PGQITF(ITF)`：查询图像传递函数。
    pgqitf / cpgqitf (itf: *mut c_int) {
        guard(move || {
            if let Some(d) = sess().current() {
                put_i32(itf, d.qitf());
            }
        })
    }
}

/// `PGCTAB(L,R,G,B,NC,CONTRA,BRIGHT)`：用 RGB 控制点数组填充色表。
///
/// 颜色索引范围为 `0..NC-1`（与原版 C 包装一致；Fortran 版的
/// `CI1/CI2` 由包装层固定）。`L`（亮度控制点）、`CONTRA`、`BRIGHT` 按原版
/// 公式 `l' = (l-0.5)*CONTRA + 0.5 + BRIGHT` 调整各控制点亮度后写为
/// `R'=R·l'` 等。
#[no_mangle]
pub extern "C" fn pgctab(
    l: *const f32,
    r: *const f32,
    g: *const f32,
    b: *const f32,
    nc: c_int,
    contra: f32,
    bright: f32,
) {
    guard(move || {
        let lv = f32s(l, nc);
        let mut rv: Vec<f32> = f32s(r, nc).to_vec();
        let mut gv: Vec<f32> = f32s(g, nc).to_vec();
        let mut bv: Vec<f32> = f32s(b, nc).to_vec();
        // 原版亮度调整：l' = (l-0.5)*CONTRA + 0.5 + BRIGHT（clamp 到 0..1）
        for i in 0..rv.len() {
            let mut f = 0.5f32;
            if !lv.is_empty() {
                let x = lv[i.min(lv.len() - 1)];
                f = (x - 0.5) * contra + 0.5 + bright;
            }
            f = f.clamp(0.0, 1.0);
            rv[i] *= f;
            gv[i] *= f;
            bv[i] *= f;
        }
        if let Some(d) = sess().current_mut() {
            let _ = d.ctab(0, nc - 1, &rv, &gv, &bv);
        }
    })
}

/// `cpgctab`：同 [`pgctab`]（原版 C 包装名）。
#[no_mangle]
pub extern "C" fn cpgctab(
    l: *const f32,
    r: *const f32,
    g: *const f32,
    b: *const f32,
    nc: c_int,
    contra: f32,
    bright: f32,
) {
    pgctab(l, r, g, b, nc, contra, bright);
}
