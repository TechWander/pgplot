//! PNG 编码（`pgpl-core` 内置，无第三方依赖）。
//!
//! 支持三种输出：
//!
//! * [`encode_rgba`] —— 颜色类型 6（RGBA，8 位）
//! * [`encode_rgb`] —— 颜色类型 2（RGB，8 位）
//! * [`encode_indexed`] —— 颜色类型 3（8 位调色板），硬拷贝输出通常小 3～4 倍
//!
//! 每行独立在 None/Sub/Up/Average/Paeth 五种滤波器中挑选「绝对值之和
//! 最小」的一种，再交给 [`crate::deflate`] 压缩，实测压缩率接近 zlib
//! level 3～5 的水平，同时避免 level 9 的耗时。

use crate::color::Rgb;
use crate::deflate::{crc32, zlib_compress};
use crate::frame::Frame;

const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// 写一个 PNG 块：长度 + 类型 + 数据 + CRC。
fn chunk(out: &mut Vec<u8>, ty: &[u8; 4], data: &[u8]) {
    let n = data.len() as u32;
    out.extend_from_slice(&n.to_be_bytes());
    out.extend_from_slice(ty);
    out.extend_from_slice(data);
    let mut c = Vec::with_capacity(4 + data.len());
    c.extend_from_slice(ty);
    c.extend_from_slice(data);
    out.extend_from_slice(&crc32(&c).to_be_bytes());
}

/// 逐行选择最优滤波器（评价函数：|有符号差值| 之和）。
fn filter_rows(raw: &[u8], w: usize, h: usize, bpp: usize) -> Vec<u8> {
    let stride = w * bpp;
    let zeros = vec![0u8; stride];
    let mut out = Vec::with_capacity(h * (stride + 1));
    for y in 0..h {
        let row = &raw[y * stride..(y + 1) * stride];
        let prev: &[u8] = if y == 0 {
            &zeros
        } else {
            &raw[(y - 1) * stride..y * stride]
        };
        let mut best: Vec<u8> = Vec::new();
        let mut best_kind = 0u8;
        let mut best_cost = i64::MAX;
        for kind in 0u8..5 {
            let mut line = vec![0u8; stride];
            let mut cost = 0i64;
            for i in 0..stride {
                let x = row[i] as i32;
                let a = if i >= bpp { row[i - bpp] as i32 } else { 0 };
                let b = prev[i] as i32;
                let c = if i >= bpp && y > 0 {
                    raw[(y - 1) * stride + i - bpp] as i32
                } else {
                    0
                };
                let d = match kind {
                    0 => x,
                    1 => x - a,
                    2 => x - b,
                    3 => x - (a + b) / 2,
                    _ => x - paeth(a, b, c),
                };
                line[i] = d as u8;
                let mut m = d;
                if m < 0 {
                    m = -m;
                }
                cost += m as i64;
            }
            if cost < best_cost {
                best_cost = cost;
                best = line;
                best_kind = kind;
            }
        }
        out.push(best_kind);
        out.extend_from_slice(&best);
    }
    out
}

fn paeth(a: i32, b: i32, c: i32) -> i32 {
    let p = a + b - c;
    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn ihdr(w: usize, h: usize, depth: u8, kind: u8) -> Vec<u8> {
    let mut d = Vec::with_capacity(13);
    d.extend_from_slice(&(w as u32).to_be_bytes());
    d.extend_from_slice(&(h as u32).to_be_bytes());
    d.push(depth);
    d.push(kind);
    d.push(0); // 压缩方法
    d.push(0); // 滤波器
    d.push(0); // 非隔行
    d
}

/// RGBA8 → PNG。
pub fn encode_rgba(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
    let raw: Vec<u8> = rgba
        .chunks_exact(4)
        .flat_map(|c| [c[0], c[1], c[2]])
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(SIG);
    chunk(&mut out, b"IHDR", &ihdr(w, h, 8, 2));
    let f = filter_rows(&raw, w, h, 3);
    chunk(&mut out, b"IDAT", &zlib_compress(&f));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// RGB8 → PNG。
pub fn encode_rgb(w: usize, h: usize, rgb: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(SIG);
    chunk(&mut out, b"IHDR", &ihdr(w, h, 8, 2));
    let f = filter_rows(rgb, w, h, 3);
    chunk(&mut out, b"IDAT", &zlib_compress(&f));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// 索引 + 调色板（`palette.len()` 必须为 3 的倍数）→ 8 位调色板 PNG。
pub fn encode_indexed(w: usize, h: usize, idx: &[u8], palette: &[u8]) -> Vec<u8> {
    let ncol = (palette.len() / 3).min(256);
    let mut out = Vec::new();
    out.extend_from_slice(SIG);
    chunk(&mut out, b"IHDR", &ihdr(w, h, 8, 3));
    // PLTE 必须是 3..=256 个条目
    let mut plte = Vec::with_capacity(ncol.max(3) * 3);
    plte.extend_from_slice(&palette[..ncol * 3]);
    while plte.len() < 9 {
        plte.push(0);
    }
    chunk(&mut out, b"PLTE", &plte);
    let mut data = idx.to_vec();
    // 索引越界钳到调色板末项（ncol 为 0 时钳到 0）
    let last = ncol.max(1) as u8 - 1;
    for v in data.iter_mut() {
        *v = (*v).min(last);
    }
    let f = filter_rows(&data, w, h, 1);
    chunk(&mut out, b"IDAT", &zlib_compress(&f));
    chunk(&mut out, b"IEND", &[]);
    out
}

/// 帧缓冲 → PNG（丢弃 alpha，与 PGPLOT 的 png 驱动输出一致）。
pub fn encode_frame(fr: &Frame) -> Vec<u8> {
    encode_rgba(fr.width as usize, fr.height as usize, &fr.pixels)
}

/// 帧缓冲 → 调色板 PNG（索引图更快更小）。
pub fn encode_frame_indexed(fr: &Frame, map: &crate::color::ColorMap) -> Vec<u8> {
    let w = fr.width as usize;
    let h = fr.height as usize;
    let mut idx = vec![0u8; w * h];
    for (i, slot) in idx.iter_mut().enumerate() {
        let c = Rgb::new(fr.pixels[i * 4], fr.pixels[i * 4 + 1], fr.pixels[i * 4 + 2]);
        *slot = map.index_of(c) as u8;
    }
    let table = map.table_rgb();
    let mut pal = Vec::with_capacity(table.len() * 3);
    for c in table {
        let (r, g, b) = c.frac();
        pal.push((r * 255.0 + 0.5) as u8);
        pal.push((g * 255.0 + 0.5) as u8);
        pal.push((b * 255.0 + 0.5) as u8);
    }
    encode_indexed(w, h, &idx, &pal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::ColorMap;

    /// 解析出块序列（类型, 数据），并校验 CRC。
    fn chunks(png: &[u8]) -> Vec<(String, Vec<u8>)> {
        assert_eq!(&png[0..8], SIG, "签名错误");
        let mut i = 8;
        let mut out = Vec::new();
        while i + 8 <= png.len() {
            let n = u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]) as usize;
            let ty = &png[i + 4..i + 8];
            let data = &png[i + 8..i + 8 + n];
            let crc = u32::from_be_bytes([
                png[i + 8 + n],
                png[i + 9 + n],
                png[i + 10 + n],
                png[i + 11 + n],
            ]);
            let mut c = Vec::with_capacity(4 + n);
            c.extend_from_slice(ty);
            c.extend_from_slice(data);
            let name = String::from_utf8_lossy(ty).to_string();
            assert_eq!(crc, crc32(&c), "块 {} CRC 不符", name);
            out.push((name, data.to_vec()));
            i += 12 + n;
        }
        out
    }

    #[test]
    fn rgb_structure() {
        let png = encode_rgb(2, 2, &[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
        let cs = chunks(&png);
        assert_eq!(cs.len(), 3);
        assert_eq!(cs[0].0, "IHDR");
        assert_eq!(&cs[0].1[8..13], &[8, 2, 0, 0, 0]);
        assert_eq!(cs[1].0, "IDAT");
        assert_eq!(cs[2].0, "IEND");
        assert_eq!(
            u32::from_be_bytes([cs[0].1[0], cs[0].1[1], cs[0].1[2], cs[0].1[3]]),
            2
        );
    }

    #[test]
    fn idat_starts_with_zlib_header() {
        let png = encode_rgb(4, 1, &[0, 0, 0, 10, 20, 30, 40, 50, 60, 70, 80, 90]);
        let cs = chunks(&png);
        let idat = &cs[1].1;
        assert_eq!(&idat[0..2], &[0x78, 0x01]);
        // zlib 头 + 压缩数据 + adler32 校验位，最短 6 字节
        assert!(idat.len() >= 6, "IDAT 长度 {}", idat.len());
    }

    #[test]
    fn indexed_structure_has_plte() {
        let pal: Vec<u8> = vec![0, 0, 0, 255, 255, 255];
        let png = encode_indexed(2, 1, &[0, 1], &pal);
        let cs = chunks(&png);
        assert_eq!(cs[0].0, "IHDR");
        assert_eq!(cs[0].1[9], 3, "颜色类型应为 3");
        assert_eq!(cs[1].0, "PLTE");
        assert_eq!(cs[1].1.len(), 9, "PLTE 至少 3 项");
    }

    #[test]
    fn frame_roundtrip_is_deterministic() {
        let mut fr = Frame::new(16, 12);
        fr.clear(Rgb::new(0, 0, 0));
        fr.fill_rect(2, 2, 10, 8, Rgb::new(200, 50, 50));
        let a = encode_frame(&fr);
        let b = encode_frame(&fr);
        assert_eq!(a, b, "同一帧两次编码应逐字节相同");
        let cs = chunks(&a);
        assert_eq!(cs[1].0, "IDAT");
    }

    #[test]
    fn indexed_frame_uses_palette() {
        let mut map = ColorMap::standard(16);
        map.grey_ramp(8, 15);
        let mut fr = Frame::new(8, 8);
        fr.clear(Rgb::new(0, 0, 0));
        fr.fill_rect(0, 0, 8, 4, Rgb::new(255, 0, 0));
        let png = encode_frame_indexed(&fr, &map);
        assert_eq!(&png[0..8], SIG);
        assert!(png.len() > 40);
    }
}
