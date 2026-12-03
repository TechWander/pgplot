//! 远程协议编解码。
//!
//! # 帧格式
//!
//! `[type: u8][len: u32 LE][payload: len 字节]`，多字节整数一律小端。
//! `len` 上限 [`MAX_FRAME`]（图像整页约 580 KiB，32 MiB 足够且可防御
//! 畸形流）。
//!
//! # 消息
//!
//! 远端（绘图进程）→ 展示端：
//!
//! | type | 消息 | 语义 |
//! |------|------|------|
//! | 1 | `Open` | 连接首帧，宣告页面尺寸与分辨率 |
//! | 2 | `BeginPage` | 新页开始（首个 `Prims` 前用背景清屏） |
//! | 3 | `Prims` | 一批图元 + 渲染上下文（背景、页高、色表） |
//! | 4 | `Present` | 当前帧提交显示 |
//! | 5 | `EndPage` | 页结束 |
//! | 6 | `Erase` | 清屏（下一帧 `Prims` 重涂背景） |
//! | 7 | `Close` | 关闭连接 |
//!
//! 展示端 → 远端：`Cursor`（游标像素坐标）、`Key`（字符码），
//! 对应原版 `PGBAND`/`PGCURS` 交互。
//!
//! # 图元编码
//!
//! 与 [`pgpl_kern::driver::Prim`] 一一对应（坐标为像素、y 向下）：
//!
//! - Stroke：`tag | n | pts | width | style | color`；
//! - Fill：`tag | rings | color | style | width | hatch(3×f32)`；
//! - Image：`tag | dst(4×f32) | w | h | 索引数据 | 色表 | smooth`；
//! - Clip：`tag | has | rect(4×f32)`。
//!
//! `f32` 用 `to_le_bytes`/`from_le_bytes` 精确往返。

use std::io::{self, Read, Write};

use pgpl_core::color::Rgb;
use pgpl_core::geom::{Pt, Rect};
use pgpl_core::image::Image;
use pgpl_kern::driver::{FillStyle, LineStyle, Prim};
use std::sync::Arc;

/// 单帧 payload 上限（防御畸形流）。
pub const MAX_FRAME: u32 = 1 << 28;

/// 远端 → 展示端消息。
#[derive(Clone, Debug)]
pub enum ToViewer {
    /// 连接首帧：页面像素尺寸与分辨率。
    Open {
        w: u32,
        h: u32,
        dpix: f32,
        dpiy: f32,
    },
    /// 新页开始。
    BeginPage,
    /// 一批图元与渲染上下文。
    Prims {
        bg: Rgb,
        page_h: f32,
        cmap: Vec<Rgb>,
        prims: Vec<Prim>,
    },
    /// 提交当前帧显示。
    Present,
    /// 页结束。
    EndPage,
    /// 清屏。
    Erase,
    /// 关闭连接。
    Close,
}

/// 展示端 → 远端消息（交互事件）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToRemote {
    /// 游标位置（展示端像素坐标，y 向下）。
    Cursor { x: f32, y: f32 },
    /// 按键字符码。
    Key(u8),
}

// ---------------------------------------------------------------- 帧层

/// 写一帧：`type + len + payload`。
pub fn write_frame(w: &mut impl Write, ty: u8, payload: &[u8]) -> io::Result<()> {
    let mut head = [0u8; 5];
    head[0] = ty;
    head[1..5].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    w.write_all(&head)?;
    w.write_all(payload)?;
    w.flush()
}

/// 读一帧。返回 `(type, payload)`；流关闭返回 `Ok(None)` 之外——本函数
/// 遇 EOF 时返回错误 `UnexpectedEof`，调用方可用 [`read_frame_opt`] 区分。
pub fn read_frame(r: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
    read_frame_opt(r)?.ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "stream closed"))
}

/// 读一帧；EOF（流正常关闭）返回 `None`。
pub fn read_frame_opt(r: &mut impl Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut head = [0u8; 5];
    match r.read_exact(&mut head) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let ty = head[0];
    let len = u32::from_le_bytes([head[1], head[2], head[3], head[4]]);
    if len > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut payload = vec![0u8; len as usize];
    r.read_exact(&mut payload)?;
    Ok(Some((ty, payload)))
}

// ---------------------------------------------------------------- 字节流辅助

fn put_f32(v: &mut Vec<u8>, x: f32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn put_u32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn put_u16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}

/// 游标：顺序读出 `get_*` 系列的镜像。
struct Buf<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Buf<'a> {
    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.i + n > self.b.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "truncated payload",
            ));
        }
        let s = &self.b[self.i..self.i + n];
        self.i += n;
        Ok(s)
    }
    fn f32(&mut self) -> io::Result<f32> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn pts(&mut self, n: usize) -> io::Result<Vec<Pt>> {
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            let x = self.f32()?;
            let y = self.f32()?;
            v.push(Pt::new(x, y));
        }
        Ok(v)
    }
}

fn style_code(s: &LineStyle) -> u8 {
    match s {
        LineStyle::Solid => 0,
        LineStyle::Dash { .. } => 1,
    }
}

fn enc_style(v: &mut Vec<u8>, s: &LineStyle) {
    v.push(style_code(s));
    if let LineStyle::Dash { code, pat } = s {
        v.push(*code);
        for p in pat {
            put_f32(v, *p);
        }
    }
}

fn dec_style(b: &mut Buf<'_>) -> io::Result<LineStyle> {
    Ok(match b.u8()? {
        1 => {
            let code = b.u8()?;
            let mut pat = [0.0f32; 8];
            for p in &mut pat {
                *p = b.f32()?;
            }
            LineStyle::Dash { code, pat }
        }
        _ => LineStyle::Solid,
    })
}

fn fill_code(s: &FillStyle) -> u8 {
    match s {
        FillStyle::Solid => 1,
        FillStyle::Border => 2,
        FillStyle::Interior => 3,
        FillStyle::Hatch => 4,
        FillStyle::HatchBorder => 5,
    }
}

fn enc_rgb(v: &mut Vec<u8>, c: Rgb) {
    v.push(c.r);
    v.push(c.g);
    v.push(c.b);
}

fn dec_rgb(b: &mut Buf<'_>) -> io::Result<Rgb> {
    Ok(Rgb::new(b.u8()?, b.u8()?, b.u8()?))
}

// ---------------------------------------------------------------- 图元

/// 编码一批图元（`Prims` payload 的图元段）。
pub fn enc_prims(prims: &[Prim]) -> Vec<u8> {
    let mut v = Vec::with_capacity(64);
    put_u32(&mut v, prims.len() as u32);
    for p in prims {
        match p {
            Prim::Stroke {
                pts,
                width,
                style,
                color,
            } => {
                v.push(1);
                put_u32(&mut v, pts.len() as u32);
                for pt in pts {
                    put_f32(&mut v, pt.x);
                    put_f32(&mut v, pt.y);
                }
                put_f32(&mut v, *width);
                enc_style(&mut v, style);
                put_u16(&mut v, *color);
            }
            Prim::Fill {
                rings,
                color,
                style,
                width,
                hatch,
            } => {
                v.push(2);
                put_u32(&mut v, rings.len() as u32);
                for ring in rings {
                    put_u32(&mut v, ring.len() as u32);
                    for pt in ring {
                        put_f32(&mut v, pt.x);
                        put_f32(&mut v, pt.y);
                    }
                }
                put_u16(&mut v, *color);
                v.push(fill_code(style));
                put_f32(&mut v, *width);
                put_f32(&mut v, hatch.0);
                put_f32(&mut v, hatch.1);
                put_f32(&mut v, hatch.2);
            }
            Prim::Image {
                dst,
                img,
                cmap,
                smooth,
            } => {
                v.push(3);
                put_f32(&mut v, dst.x0);
                put_f32(&mut v, dst.y0);
                put_f32(&mut v, dst.x1);
                put_f32(&mut v, dst.y1);
                put_u32(&mut v, img.w as u32);
                put_u32(&mut v, img.h as u32);
                v.extend_from_slice(&img.data);
                v.push(cmap.len().min(u16::MAX as usize) as u8);
                put_u16(&mut v, cmap.len() as u16);
                for c in cmap.table_rgb() {
                    enc_rgb(&mut v, *c);
                }
                v.push(*smooth as u8);
            }
            Prim::Clip { rect } => {
                v.push(4);
                v.push(rect.is_some() as u8);
                if let Some((x0, y0, x1, y1)) = rect {
                    put_f32(&mut v, *x0);
                    put_f32(&mut v, *y0);
                    put_f32(&mut v, *x1);
                    put_f32(&mut v, *y1);
                }
            }
        }
    }
    v
}

/// 解码一批图元。
pub fn dec_prims(buf: &[u8]) -> io::Result<Vec<Prim>> {
    let mut b = Buf { b: buf, i: 0 };
    let n = b.u32()? as usize;
    if n > (1 << 24) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "too many prims"));
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let prim = match b.u8()? {
            1 => {
                let npts = b.u32()? as usize;
                let pts = b.pts(npts)?;
                let width = b.f32()?;
                let style = dec_style(&mut b)?;
                let color = b.u16()?;
                Prim::Stroke {
                    pts,
                    width,
                    style,
                    color,
                }
            }
            2 => {
                let nr = b.u32()? as usize;
                let mut rings = Vec::with_capacity(nr);
                for _ in 0..nr {
                    let m = b.u32()? as usize;
                    rings.push(b.pts(m)?);
                }
                let color = b.u16()?;
                let style = match b.u8()? {
                    2 => FillStyle::Border,
                    3 => FillStyle::Interior,
                    4 => FillStyle::Hatch,
                    5 => FillStyle::HatchBorder,
                    _ => FillStyle::Solid,
                };
                let width = b.f32()?;
                let (h0, h1, h2) = (b.f32()?, b.f32()?, b.f32()?);
                Prim::Fill {
                    rings,
                    color,
                    style,
                    width,
                    hatch: (h0, h1, h2),
                }
            }
            3 => {
                let x0 = b.f32()?;
                let y0 = b.f32()?;
                let x1 = b.f32()?;
                let y1 = b.f32()?;
                let w = b.u32()? as usize;
                let h = b.u32()? as usize;
                if w * h > (1 << 26) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "image too large",
                    ));
                }
                let data = b.take(w * h)?.to_vec();
                let _ncol8 = b.u8()?;
                let ncol = b.u16()? as usize;
                let mut table = Vec::with_capacity(ncol);
                for _ in 0..ncol {
                    table.push(dec_rgb(&mut b)?);
                }
                let smooth = b.u8()? != 0;
                let img = Image { w, h, data };
                Prim::Image {
                    dst: Rect::new(x0, y0, x1, y1),
                    img: Arc::new(img),
                    cmap: Arc::new(pgpl_core::color::ColorMap::from_table(&table)),
                    smooth,
                }
            }
            4 => {
                let has = b.u8()? != 0;
                let rect = if has {
                    Some((b.f32()?, b.f32()?, b.f32()?, b.f32()?))
                } else {
                    None
                };
                Prim::Clip { rect }
            }
            t => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("unknown prim tag {t}"),
                ));
            }
        };
        out.push(prim);
    }
    Ok(out)
}

/// 编码色表（`ncol u16 + RGB×ncol`）。
pub fn enc_cmap(table: &[Rgb]) -> Vec<u8> {
    let mut v = Vec::with_capacity(table.len() * 3 + 2);
    put_u16(&mut v, table.len() as u16);
    for c in table {
        enc_rgb(&mut v, *c);
    }
    v
}

/// 解码色表。
pub fn dec_cmap(buf: &[u8]) -> io::Result<Vec<Rgb>> {
    let mut b = Buf { b: buf, i: 0 };
    let n = b.u16()? as usize;
    let mut t = Vec::with_capacity(n);
    for _ in 0..n {
        t.push(dec_rgb(&mut b)?);
    }
    Ok(t)
}

// ---------------------------------------------------------------- 消息层

const TY_OPEN: u8 = 1;
const TY_BEGIN: u8 = 2;
const TY_PRIMS: u8 = 3;
const TY_PRESENT: u8 = 4;
const TY_END: u8 = 5;
const TY_ERASE: u8 = 6;
const TY_CLOSE: u8 = 7;
const TY_CURSOR: u8 = 1;
const TY_KEY: u8 = 2;

/// 编码远端 → 展示端消息为 `(type, payload)`。
pub fn enc_to_viewer(msg: &ToViewer) -> (u8, Vec<u8>) {
    match msg {
        ToViewer::Open { w, h, dpix, dpiy } => {
            let mut v = Vec::with_capacity(20);
            put_u32(&mut v, *w);
            put_u32(&mut v, *h);
            put_f32(&mut v, *dpix);
            put_f32(&mut v, *dpiy);
            (TY_OPEN, v)
        }
        ToViewer::BeginPage => (TY_BEGIN, Vec::new()),
        ToViewer::Prims {
            bg,
            page_h,
            cmap,
            prims,
        } => {
            let mut v = Vec::new();
            enc_rgb(&mut v, *bg);
            put_f32(&mut v, *page_h);
            v.extend_from_slice(&enc_cmap(cmap));
            v.extend_from_slice(&enc_prims(prims));
            (TY_PRIMS, v)
        }
        ToViewer::Present => (TY_PRESENT, Vec::new()),
        ToViewer::EndPage => (TY_END, Vec::new()),
        ToViewer::Erase => (TY_ERASE, Vec::new()),
        ToViewer::Close => (TY_CLOSE, Vec::new()),
    }
}

/// 解码远端 → 展示端消息。
pub fn dec_to_viewer(ty: u8, payload: &[u8]) -> io::Result<ToViewer> {
    let mut b = Buf { b: payload, i: 0 };
    Ok(match ty {
        TY_OPEN => ToViewer::Open {
            w: b.u32()?,
            h: b.u32()?,
            dpix: b.f32()?,
            dpiy: b.f32()?,
        },
        TY_BEGIN => ToViewer::BeginPage,
        TY_PRIMS => {
            let bg = dec_rgb(&mut b)?;
            let page_h = b.f32()?;
            let n = b.u16()? as usize;
            let mut cmap = Vec::with_capacity(n);
            for _ in 0..n {
                cmap.push(dec_rgb(&mut b)?);
            }
            let prims = dec_prims(&payload[b.i..])?;
            ToViewer::Prims {
                bg,
                page_h,
                cmap,
                prims,
            }
        }
        TY_PRESENT => ToViewer::Present,
        TY_END => ToViewer::EndPage,
        TY_ERASE => ToViewer::Erase,
        TY_CLOSE => ToViewer::Close,
        t => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unknown message {t}"),
            ))
        }
    })
}

/// 编码展示端 → 远端消息为 `(type, payload)`。
pub fn enc_to_remote(msg: &ToRemote) -> (u8, Vec<u8>) {
    match msg {
        ToRemote::Cursor { x, y } => {
            let mut v = Vec::with_capacity(8);
            put_f32(&mut v, *x);
            put_f32(&mut v, *y);
            (TY_CURSOR, v)
        }
        ToRemote::Key(k) => (TY_KEY, vec![*k]),
    }
}

/// 解码展示端 → 远端消息。
pub fn dec_to_remote(ty: u8, payload: &[u8]) -> io::Result<ToRemote> {
    let mut b = Buf { b: payload, i: 0 };
    Ok(match ty {
        TY_CURSOR => ToRemote::Cursor {
            x: b.f32()?,
            y: b.f32()?,
        },
        TY_KEY => ToRemote::Key(b.u8()?),
        t => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unknown event {t}"),
            ))
        }
    })
}

// ---------------------------------------------------------------- 测试

#[cfg(test)]
mod tests {
    use super::*;
    use pgpl_core::color::ColorMap;
    use pgpl_core::frame::Frame;
    use pgpl_kern::driver::{FillStyle, LineStyle, Prim};

    /// 帧往返（经内存缓冲）。
    fn roundtrip(ty: u8, payload: &[u8]) -> io::Result<(u8, Vec<u8>)> {
        let mut buf: Vec<u8> = Vec::new();
        write_frame(&mut buf, ty, payload)?;
        let mut cur = io::Cursor::new(&buf);
        read_frame(&mut cur)
    }

    #[test]
    fn frames_roundtrip() {
        let (t, p) = roundtrip(42, b"hello").unwrap();
        assert_eq!((t, p.as_slice()), (42, b"hello".as_slice()));
        // 空帧
        let (t, p) = roundtrip(7, b"").unwrap();
        assert_eq!(t, 7);
        assert!(p.is_empty());
        // 畸形长度
        let bad = [3u8, 0xFF, 0xFF, 0xFF, 0xFF];
        let mut cur = io::Cursor::new(bad.to_vec());
        assert!(read_frame(&mut cur).is_err(), "超大帧应被拒绝");
    }

    /// 构造覆盖全部变体的图元集合。
    fn sample_prims() -> Vec<Prim> {
        vec![
            Prim::Stroke {
                pts: vec![
                    Pt::new(10.5, 20.25),
                    Pt::new(300.0, 400.0),
                    Pt::new(1.0, 2.0),
                ],
                width: 2.5,
                style: LineStyle::Dash {
                    code: 3,
                    pat: [8.0, 6.0, 1.0, 6.0, 8.0, 6.0, 1.0, 6.0],
                },
                color: 2,
            },
            Prim::Stroke {
                pts: vec![Pt::new(0.0, 0.0)],
                width: 1.0,
                style: LineStyle::Solid,
                color: 65535,
            },
            Prim::Fill {
                rings: vec![
                    vec![Pt::new(0.0, 0.0), Pt::new(100.0, 0.0), Pt::new(50.0, 80.0)],
                    vec![
                        Pt::new(40.0, 30.0),
                        Pt::new(60.0, 30.0),
                        Pt::new(50.0, 45.0),
                    ],
                ],
                color: 3,
                style: FillStyle::HatchBorder,
                width: 1.5,
                hatch: (45.0, 8.0, 2.0),
            },
            Prim::Image {
                dst: Rect::new(10.0, 20.0, 50.0, 44.0),
                img: Arc::new(Image {
                    w: 4,
                    h: 3,
                    data: (0..12u8).collect(),
                }),
                cmap: Arc::new(ColorMap::standard(16)),
                smooth: true,
            },
            Prim::Clip {
                rect: Some((1.0, 2.0, 3.5, 4.5)),
            },
            Prim::Clip { rect: None },
        ]
    }

    #[test]
    fn prims_roundtrip() {
        let prims = sample_prims();
        let enc = enc_prims(&prims);
        let back = dec_prims(&enc).unwrap();
        assert_eq!(back.len(), prims.len());
        // Stroke（含 Dash 图案与 u16 颜色）
        match (&prims[0], &back[0]) {
            (
                Prim::Stroke {
                    pts,
                    width,
                    style: LineStyle::Dash { code, pat },
                    color,
                },
                Prim::Stroke {
                    pts: p2,
                    width: w2,
                    style: LineStyle::Dash { code: c2, pat: q2 },
                    color: k2,
                },
            ) => {
                assert_eq!(pts, p2);
                assert_eq!(width, w2);
                assert_eq!(code, c2);
                assert_eq!(pat, q2);
                assert_eq!(color, k2);
            }
            _ => panic!("变体不匹配"),
        }
        // Fill（含阴影线三元组）
        match (&prims[2], &back[2]) {
            (
                Prim::Fill {
                    rings,
                    color,
                    style,
                    width,
                    hatch,
                },
                Prim::Fill {
                    rings: r2,
                    color: c2,
                    style: s2,
                    width: w2,
                    hatch: h2,
                },
            ) => {
                assert_eq!(rings, r2);
                assert_eq!((color, style, width, hatch), (c2, s2, w2, h2));
            }
            _ => panic!("变体不匹配"),
        }
        // Image（含色表）
        match (&prims[3], &back[3]) {
            (
                Prim::Image {
                    dst,
                    img,
                    cmap,
                    smooth,
                },
                Prim::Image {
                    dst: d2,
                    img: i2,
                    cmap: m2,
                    smooth: s2,
                },
            ) => {
                assert_eq!(
                    (dst.x0, dst.y0, dst.x1, dst.y1),
                    (d2.x0, d2.y0, d2.x1, d2.y1)
                );
                assert_eq!((img.w, img.h, &img.data), (i2.w, i2.h, &i2.data));
                assert_eq!(cmap.table_rgb(), m2.table_rgb(), "色表应无损往返");
                assert_eq!(smooth, s2);
            }
            _ => panic!("变体不匹配"),
        }
        // Clip 两态
        assert_eq!(format!("{:?}", prims[5]), format!("{:?}", back[5]));
    }

    #[test]
    fn prims_reject_truncated() {
        let mut enc = enc_prims(&sample_prims());
        // 逐字节截断：解码要么成功要么报错，绝不 panic
        for n in 0..enc.len() {
            assert!(dec_prims(&enc[..n]).is_err(), "截断到 {n} 应报错");
        }
        // 未知 tag
        enc[4] = 9;
        assert!(dec_prims(&enc).is_err());
    }

    #[test]
    fn cmap_roundtrip() {
        let cm = ColorMap::standard(33);
        let enc = enc_cmap(cm.table_rgb());
        let back = dec_cmap(&enc).unwrap();
        assert_eq!(back.as_slice(), cm.table_rgb());
    }

    #[test]
    fn messages_roundtrip() {
        let msgs = vec![
            ToViewer::Open {
                w: 850,
                h: 680,
                dpix: 85.0,
                dpiy: 85.0,
            },
            ToViewer::BeginPage,
            ToViewer::Prims {
                bg: Rgb::new(0, 0, 0),
                page_h: 680.0,
                cmap: ColorMap::standard(16).table_rgb().to_vec(),
                prims: sample_prims(),
            },
            ToViewer::Present,
            ToViewer::EndPage,
            ToViewer::Erase,
            ToViewer::Close,
        ];
        for m in &msgs {
            let (ty, payload) = enc_to_viewer(m);
            let (t2, p2) = roundtrip(ty, &payload).unwrap();
            let back = dec_to_viewer(t2, &p2).unwrap();
            assert_eq!(format!("{m:?}"), format!("{back:?}"), "消息往返应相等");
        }
        let evs = [ToRemote::Cursor { x: 123.5, y: 9.25 }, ToRemote::Key(b'A')];
        for e in &evs {
            let (ty, payload) = enc_to_remote(e);
            let (t2, p2) = roundtrip(ty, &payload).unwrap();
            assert_eq!(*e, dec_to_remote(t2, &p2).unwrap());
        }
    }

    /// 编码端与展示端渲染一致性：同一图元本地渲染与解码后渲染的
    /// 像素应完全一致（协议无损的直接证据）。
    #[test]
    fn prims_render_identically_after_roundtrip() {
        let cmap: &'static ColorMap = Box::leak(Box::new(ColorMap::standard(16)));
        let prims = vec![
            Prim::Stroke {
                pts: vec![Pt::new(10.0, 10.0), Pt::new(90.0, 90.0)],
                width: 2.0,
                style: LineStyle::Solid,
                color: 1,
            },
            Prim::Fill {
                rings: vec![vec![
                    Pt::new(30.0, 20.0),
                    Pt::new(70.0, 20.0),
                    Pt::new(70.0, 50.0),
                    Pt::new(30.0, 50.0),
                ]],
                color: 2,
                style: FillStyle::Solid,
                width: 1.0,
                hatch: (0.0, 0.0, 0.0),
            },
        ];
        let ctx = pgpl_kern::driver::RenderCtx {
            colors: cmap,
            bg: Rgb::new(0, 0, 0),
            page_h: 100.0,
        };
        let mut a = Frame::new(100, 100);
        pgpl_drivers::rasterize::render(&mut a, &prims, &ctx);
        let back = dec_prims(&enc_prims(&prims)).unwrap();
        let mut b = Frame::new(100, 100);
        pgpl_drivers::rasterize::render(&mut b, &back, &ctx);
        assert_eq!(a.pixels, b.pixels, "往返前后渲染像素应逐位一致");
    }
}
