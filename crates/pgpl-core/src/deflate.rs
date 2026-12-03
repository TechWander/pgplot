//! DEFLATE/zlib 压缩与 CRC/Adler 校验 —— 仅依赖 `std`。
//!
//! 用途：PNG 的 IDAT 是 zlib 流，PostScript 的 ASCII85+Flate 图像块、
//! 远程协议的光栅载荷也复用这里的压缩器。
//!
//! 压缩策略：**LZ77 + 固定 Huffman 块**（BTYPE=01）。相比 dynamic
//! Huffman，固定码不需要统计与码表输出，编码速度快、实现简单，对
//! 绘图这类「大片纯色 + 短匹配」的数据压缩率损失通常在几个百分点；
//! 当输出反而变大时（噪声图）自动退化为 stored 块，保证不会膨胀。

/// Adler-32（zlib 尾部校验）。
pub fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let (mut a, mut b) = (1u32, 0u32);
    for &v in data {
        a = (a + v as u32) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

/// CRC-32（PNG 块校验，多项式 0xEDB88320）。
pub fn crc32(data: &[u8]) -> u32 {
    let table = crc_table();
    let mut c = 0xFFFF_FFFFu32;
    for &v in data {
        c = table[((c ^ v as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

fn crc_table() -> &'static [u32; 256] {
    use std::sync::OnceLock;
    static T: OnceLock<[u32; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *slot = c;
        }
        t
    })
}

/// 反转 `n` 位（Huffman 码需按 MSB→LSB 顺序写入位流）。
#[inline]
fn rev(v: u32, n: u32) -> u32 {
    debug_assert!(n <= 32, "Huffman 码长不应超过 32 位");
    let mut r = 0u32;
    for i in 0..n.min(32) {
        if (v >> i) & 1 != 0 {
            r |= 1 << (n - 1 - i);
        }
    }
    r
}

/// LSB-first 位写入器。
struct BitWriter<'a> {
    out: &'a mut Vec<u8>,
    cur: u8,
    nbit: u32,
}

impl<'a> BitWriter<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        BitWriter {
            out,
            cur: 0,
            nbit: 0,
        }
    }

    /// 写入 `n` 位，低位先出（用于长度值、距离附加位等非 Huffman 字段）。
    #[inline]
    fn put(&mut self, value: u32, count: u32) {
        debug_assert!(count <= 24);
        let mut v = value;
        let mut n = count;
        while n > 0 {
            let take = (8 - self.nbit).min(n);
            let mask = if take >= 32 {
                u32::MAX
            } else {
                (1u32 << take) - 1
            };
            self.cur |= ((v & mask) << self.nbit) as u8;
            v >>= take;
            n -= take;
            self.nbit += take;
            if self.nbit == 8 {
                self.out.push(self.cur);
                self.cur = 0;
                self.nbit = 0;
            }
        }
    }

    /// 写入一个 Huffman 码（`len` 位，MSB 先出）。
    #[inline]
    fn code(&mut self, v: u32, len: u32) {
        self.put(rev(v, len), len);
    }

    fn align(&mut self) {
        if self.nbit > 0 {
            self.out.push(self.cur);
            self.cur = 0;
            self.nbit = 0;
        }
    }
}

/// 长度符号表：(符号, 长度基数, 附加位, 附加基数)。
fn length_sym(n: usize) -> (u32, u32, u32) {
    // RFC 1951 表 3.1（285 与 284+31 均可表达长度 258，这里优先用 284）
    const T: [(u32, u16, u16); 29] = [
        (257, 3, 0),
        (258, 4, 0),
        (259, 5, 0),
        (260, 6, 0),
        (261, 7, 0),
        (262, 8, 0),
        (263, 9, 0),
        (264, 10, 0),
        (265, 11, 1),
        (266, 13, 1),
        (267, 15, 1),
        (268, 17, 1),
        (269, 19, 2),
        (270, 23, 2),
        (271, 27, 2),
        (272, 31, 2),
        (273, 35, 3),
        (274, 43, 3),
        (275, 51, 3),
        (276, 59, 3),
        (277, 67, 4),
        (278, 83, 4),
        (279, 99, 4),
        (280, 115, 4),
        (281, 131, 5),
        (282, 163, 5),
        (283, 195, 5),
        (284, 227, 5),
        (285, 258, 0),
    ];
    for &(sym, base, extra) in T.iter() {
        let base = base as usize;
        let span = 1usize << extra;
        if n < base + span {
            return (sym, (n - base) as u32, extra as u32);
        }
    }
    (284, 29, 5)
}

/// 距离符号表。
fn dist_sym(d: usize) -> (u32, u32, u32) {
    const T: [(u32, u16, u16); 30] = [
        (0, 1, 0),
        (1, 2, 0),
        (2, 3, 0),
        (3, 4, 0),
        (4, 5, 1),
        (5, 7, 1),
        (6, 9, 2),
        (7, 13, 2),
        (8, 17, 3),
        (9, 25, 3),
        (10, 33, 4),
        (11, 49, 4),
        (12, 65, 5),
        (13, 97, 5),
        (14, 129, 6),
        (15, 193, 6),
        (16, 257, 7),
        (17, 385, 7),
        (18, 513, 8),
        (19, 769, 8),
        (20, 1025, 9),
        (21, 1537, 9),
        (22, 2049, 10),
        (23, 3073, 10),
        (24, 4097, 11),
        (25, 6145, 11),
        (26, 8193, 12),
        (27, 12289, 12),
        (28, 16385, 13),
        (29, 24577, 13),
    ];
    let mut best = (0u32, 0u32, 0u32);
    for &(sym, base, extra) in T.iter() {
        let base = base as usize;
        if d >= base {
            best = (sym, (d - base) as u32, extra as u32);
        } else {
            break;
        }
    }
    best
}

/// 字面量/长度符号 → (码长, 码值)，固定 Huffman 表（RFC 1951 3.2.6）。
fn lit_code(n: u32) -> (u32, u32) {
    match n {
        0..=143 => (8, 0x30 + n),
        144..=255 => (9, 0x190 + (n - 144)),
        256..=279 => (7, n - 256),
        _ => (8, 0xC0 + (n - 280)),
    }
}

/// 生成 raw DEFLATE 流（单个最终块）。
pub fn compress_fixed(input: &[u8]) -> Vec<u8> {
    let mut body: Vec<u8> = Vec::with_capacity(input.len() / 2 + 16);
    {
        let mut bw = BitWriter::new(&mut body);
        bw.put(1, 1); // BFINAL
        bw.put(1, 2); // BTYPE = 01 (fixed)
        let mut h = build_hash(input);
        let mut i = 0usize;
        while i < input.len() {
            let (len, dist) = best_match(input, i, &h);
            if len >= 3 {
                let (sym, lextra, ln) = length_sym(len);
                let (llen, lcode) = lit_code(sym);
                bw.code(lcode, llen);
                if ln > 0 {
                    bw.put(lextra, ln);
                }
                let (dsym, dextra, dn) = dist_sym(dist);
                bw.code(dsym, 5); // 固定码距离一律 5 位
                if dn > 0 {
                    bw.put(dextra, dn);
                }
                // 更新哈希链：跳过的字节也要登记，否则后续匹配丢失
                for j in i + 1..i + len {
                    insert(input, j, &mut h);
                }
                i += len;
            } else {
                let (llen, lcode) = lit_code(input[i] as u32);
                bw.code(lcode, llen);
                insert(input, i, &mut h);
                i += 1;
            }
        }
        let (llen, lcode) = lit_code(256); // EOB
        bw.code(lcode, llen);
        bw.align();
    }
    // 若固定码反而膨胀，改用 stored 块
    let stored_len = 5 + input.len().div_ceil(65535) * 5 + input.len();
    if !input.is_empty() && body.len() + 2 > stored_len {
        return compress_stored(input);
    }
    body
}

/// 生成 raw DEFLATE stored 块序列。
fn compress_stored(input: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(input.len() + 16);
    let mut i = 0usize;
    loop {
        let n = (input.len() - i).min(65535);
        let last = i + n >= input.len();
        out.push(if last { 1 } else { 0 });
        let len = n as u16;
        out.push((len & 0xFF) as u8);
        out.push((len >> 8) as u8);
        let nlen = !len;
        out.push((nlen & 0xFF) as u8);
        out.push((nlen >> 8) as u8);
        out.extend_from_slice(&input[i..i + n]);
        i += n;
        if i >= input.len() {
            break;
        }
    }
    out
}

/// zlib 封装：CMF/FLG + raw deflate + Adler-32（大端）。
pub fn zlib_compress(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() / 2 + 32);
    out.push(0x78); // CM=8, CINFO=7 (32K 窗口)
    out.push(0x01); // FCHECK 使 (CMF*256+FLG)%31==0
    out.extend_from_slice(&compress_fixed(input));
    let a = adler32(input);
    out.push((a >> 24) as u8);
    out.push((a >> 16) as u8);
    out.push((a >> 8) as u8);
    out.push(a as u8);
    out
}

// ---------------------------------------------------------------- 匹配查找

/// 3 字节哈希索引：`head` 指向每个哈希值的最新位置，`prev` 形成链表。
struct HashIndex {
    head: Vec<i32>,
    prev: Vec<i32>,
}

const HASH_BITS: u32 = 15;
const HASH_SIZE: usize = 1 << HASH_BITS;
const MAX_CHAIN: usize = 128;
const MAX_DIST: usize = 32768;
const MIN_LEN: usize = 3;
const MAX_LEN: usize = 258;

fn hash_at(data: &[u8], i: usize) -> usize {
    let a = data[i] as usize;
    let b = data.get(i + 1).copied().unwrap_or(0) as usize;
    let c = data.get(i + 2).copied().unwrap_or(0) as usize;
    // 简单乘性哈希
    (((a << 10) ^ (b << 5) ^ c).wrapping_mul(0x9E37)) & (HASH_SIZE - 1)
}

fn build_hash(data: &[u8]) -> HashIndex {
    HashIndex {
        head: vec![-1i32; HASH_SIZE],
        prev: vec![-1i32; data.len()],
    }
}

fn insert(data: &[u8], i: usize, h: &mut HashIndex) {
    if i + MIN_LEN > data.len() {
        return;
    }
    let k = hash_at(data, i);
    h.prev[i] = h.head[k];
    h.head[k] = i as i32;
}

/// 返回位置 `i` 处的最长匹配 (len, dist)；无匹配时 len<3。
fn best_match(data: &[u8], i: usize, h: &HashIndex) -> (usize, usize) {
    if i + MIN_LEN > data.len() {
        return (0, 0);
    }
    let k = hash_at(data, i);
    let mut cand = h.head[k];
    let mut best_len = 0usize;
    let mut best_dist = 0usize;
    let mut steps = 0usize;
    let limit = i.saturating_sub(MAX_DIST);
    let max_len = (data.len() - i).min(MAX_LEN);
    while cand > limit as i32 && steps < MAX_CHAIN {
        let c = cand as usize;
        // 哈希碰撞可能连前 3 字节都不同 → 完整比较
        let mut l = 0usize;
        while l < max_len && data[c + l] == data[i + l] {
            l += 1;
        }
        if l > best_len {
            best_len = l;
            best_dist = i - c;
            if l >= max_len {
                break;
            }
        }
        cand = h.prev[c];
        steps += 1;
    }
    if best_len < MIN_LEN {
        (0, 0)
    } else {
        (best_len, best_dist)
    }
}

#[cfg(test)]
mod inflater {
    //! 最小 inflate（仅 stored + fixed Huffman），用于验证本模块的编码器。
    //! 本编码器从不输出 dynamic 块，因此这里遇到 dynamic 就报错。

    struct BitReader<'a> {
        d: &'a [u8],
        pos: usize, // 位位置
    }

    impl<'a> BitReader<'a> {
        fn bit(&mut self) -> Option<u32> {
            let i = self.pos >> 3;
            if i >= self.d.len() {
                return None;
            }
            let b = (self.d[i] >> (self.pos & 7)) & 1;
            self.pos += 1;
            Some(b as u32)
        }

        fn bits(&mut self, n: u32) -> Option<u32> {
            let mut v = 0u32;
            for i in 0..n {
                v |= self.bit()? << i;
            }
            Some(v)
        }
    }

    struct Huff {
        count: [u32; 16],
        symbol: Vec<u16>,
    }

    /// 按码长数组构造正则 Huffman 解码表（算法同 puff.c）。
    fn build(lens: &[u32]) -> Huff {
        let mut count = [0u32; 16];
        for &l in lens {
            count[l as usize] += 1;
        }
        let mut offs = [0u32; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + count[len];
        }
        let mut symbol = vec![0u16; lens.len()];
        for (sym, &l) in lens.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = sym as u16;
                offs[l as usize] += 1;
            }
        }
        Huff { count, symbol }
    }

    impl Huff {
        fn decode(&self, br: &mut BitReader) -> Option<u32> {
            let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
            for len in 1..=15 {
                code |= br.bit()? as i32;
                let left = self.count[len] as i32;
                if code - left < first {
                    return Some(self.symbol[(index + (code - first)) as usize] as u32);
                }
                index += left;
                first = (first + left) << 1;
                code <<= 1;
            }
            None
        }
    }

    fn lit_lens() -> Vec<u32> {
        (0..288)
            .map(|n| match n {
                0..=143 => 8,
                144..=255 => 9,
                256..=279 => 7,
                _ => 8,
            })
            .collect()
    }

    pub fn inflate(zlib: &[u8]) -> Option<Vec<u8>> {
        if zlib.len() < 6 {
            return None;
        }
        // 跳过 zlib 头（2 字节）与 adler32（尾 4 字节）
        let body = &zlib[2..zlib.len() - 4];
        let mut br = BitReader { d: body, pos: 0 };
        let mut out: Vec<u8> = Vec::new();
        loop {
            let last = br.bit()?;
            let typ = br.bits(2)?;
            match typ {
                0 => {
                    // stored：丢弃残余位后读 LEN/NLEN
                    br.pos = (br.pos + 7) & !7;
                    let len = br.bits(16)? as usize;
                    let _nlen = br.bits(16)?;
                    for _ in 0..len {
                        let v = br.bits(8)? as u8;
                        out.push(v);
                    }
                }
                1 => {
                    let lit = build(&lit_lens());
                    let dst = build(&[5u32; 30]);
                    loop {
                        let sym = lit.decode(&mut br)?;
                        if sym < 256 {
                            out.push(sym as u8);
                            continue;
                        }
                        if sym == 256 {
                            break;
                        }
                        let (lb, le) = LEN_TAB[(sym - 257) as usize];
                        let l = lb + br.bits(le)? as usize;
                        let ds = dst.decode(&mut br)? as usize;
                        let (db, de) = DIST_TAB[ds];
                        let d = db + br.bits(de)? as usize;
                        let start = out.len().checked_sub(d)?;
                        for k in 0..l {
                            let b = out[start + k];
                            out.push(b);
                        }
                    }
                }
                _ => return None,
            }
            if last == 1 {
                break;
            }
        }
        Some(out)
    }

    const LEN_TAB: [(usize, u32); 29] = [
        (3, 0),
        (4, 0),
        (5, 0),
        (6, 0),
        (7, 0),
        (8, 0),
        (9, 0),
        (10, 0),
        (11, 1),
        (13, 1),
        (15, 1),
        (17, 1),
        (19, 2),
        (23, 2),
        (27, 2),
        (31, 2),
        (35, 3),
        (43, 3),
        (51, 3),
        (59, 3),
        (67, 4),
        (83, 4),
        (99, 4),
        (115, 4),
        (131, 5),
        (163, 5),
        (195, 5),
        (227, 5),
        (258, 0),
    ];

    const DIST_TAB: [(usize, u32); 30] = [
        (1, 0),
        (2, 0),
        (3, 0),
        (4, 0),
        (5, 1),
        (7, 1),
        (9, 2),
        (13, 2),
        (17, 3),
        (25, 3),
        (33, 4),
        (49, 4),
        (65, 5),
        (97, 5),
        (129, 6),
        (193, 6),
        (257, 7),
        (385, 7),
        (513, 8),
        (769, 8),
        (1025, 9),
        (1537, 9),
        (2049, 10),
        (3073, 10),
        (4097, 11),
        (6145, 11),
        (8193, 12),
        (12289, 12),
        (16385, 13),
        (24577, 13),
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adler32_vectors() {
        assert_eq!(adler32(b""), 1);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn crc32_vectors() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"IHDR"), 0xA8A1_AE0A);
        assert_eq!(crc32(b"IDAT"), 0x35AF_061E);
    }

    #[test]
    fn length_and_distance_tables() {
        assert_eq!(length_sym(3), (257, 0, 0));
        assert_eq!(length_sym(10), (264, 0, 0));
        assert_eq!(length_sym(11), (265, 0, 1));
        assert_eq!(length_sym(12), (265, 1, 1));
        assert_eq!(length_sym(258), (284, 31, 5));
        assert_eq!(dist_sym(1), (0, 0, 0));
        assert_eq!(dist_sym(2), (1, 0, 0));
        assert_eq!(dist_sym(3), (2, 0, 0));
        assert_eq!(dist_sym(5), (4, 0, 1));
    }

    #[test]
    fn lit_codes() {
        assert_eq!(lit_code(0), (8, 0x30));
        assert_eq!(lit_code(143), (8, 0xBF));
        assert_eq!(lit_code(144), (9, 0x190));
        assert_eq!(lit_code(256), (7, 0));
        assert_eq!(lit_code(279), (7, 23));
        assert_eq!(lit_code(280), (8, 0xC0));
        assert_eq!(lit_code(287), (8, 0xC7));
    }

    #[test]
    fn roundtrip_empty_and_small() {
        let cases: Vec<Vec<u8>> = vec![
            vec![],
            vec![0],
            b"abc".to_vec(),
            b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_vec(),
            (0..=255u8).collect(),
            vec![7u8; 100_000],
            b"the quick brown fox jumps over the quick brown dog".to_vec(),
        ];
        for c in cases {
            let z = zlib_compress(&c);
            assert_eq!(&z[0..2], &[0x78, 0x01]);
            let back = inflater::inflate(&z).expect("解压失败");
            assert_eq!(back, c, "输入长度 {}", c.len());
            assert_eq!(
                adler32(&c),
                u32::from_be_bytes([
                    z[z.len() - 4],
                    z[z.len() - 3],
                    z[z.len() - 2],
                    z[z.len() - 1]
                ])
            );
        }
    }

    #[test]
    fn roundtrip_pattern_like_png_scanlines() {
        // 模拟 PNG 过滤后的扫描行：大量 0x00 前缀 + 稀疏变化
        let mut data = Vec::new();
        for row in 0..400 {
            data.push((row % 5) as u8);
            for x in 0..60 {
                data.push(((row * 3 + x) % 7) as u8);
            }
        }
        let z = zlib_compress(&data);
        assert_eq!(inflater::inflate(&z).unwrap(), data);
        assert!(z.len() < data.len(), "{} -> {}", data.len(), z.len());
    }

    #[test]
    fn compresses_repetitive_data() {
        let data = vec![42u8; 20000];
        let z = zlib_compress(&data);
        assert!(z.len() < data.len() / 50, "压缩后 {} 字节", z.len());
    }

    #[test]
    fn falls_back_to_stored_for_noise() {
        // 线性同余伪随机：几乎无可匹配 → 不应明显膨胀
        let mut s = 12345u32;
        let mut data = Vec::with_capacity(4096);
        for _ in 0..4096 {
            s = s.wrapping_mul(1103515245).wrapping_add(12345);
            data.push((s >> 16) as u8);
        }
        let z = zlib_compress(&data);
        assert_eq!(inflater::inflate(&z).unwrap(), data);
        assert!(z.len() <= data.len() + 32, "噪声膨胀: {}", z.len());
    }
}
