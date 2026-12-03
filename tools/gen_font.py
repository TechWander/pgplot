#!/usr/bin/env python3
"""从 PGPLOT 5.2 源码生成 pgpl-core 所需的字体数据。

输入:
  third_party/pgplot/fonts/grfont.txt  Hershey 字形数字化数据
  third_party/pgplot/src/grsymk.f      ASCII/希腊字符 -> Hershey 符号号映射表

输出:
  crates/pgpl-core/assets/grfont.bin   紧凑二进制字形表 (include_bytes! 内嵌)
  crates/pgpl-core/src/gen/hershey_map.rs  Rust 常量 (字符映射表)

用法: python3 tools/gen_font.py
"""
import os
import re
import struct
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, "third_party", "pgplot")
FONT_TXT = os.path.join(SRC, "fonts", "grfont.txt")
SYMK_F = os.path.join(SRC, "src", "grsymk.f")
ASSETS = os.path.join(ROOT, "crates", "pgpl-core", "assets")
GEN = os.path.join(ROOT, "crates", "pgpl-core", "src", "gen")


def parse_grfont(path):
    """解析 grfont.txt -> {symbol_number: (extents, [(x, y), ...])}

    记录格式: NC, LENGTH, XYGRID(1..LENGTH)
    XYGRID(1..5) = ymin, ybase, ymax, xmin, xmax
    其后为 (x, y) 坐标对, (-64, 0) 表示抬笔, (-64, -64) 表示结束。
    """
    tokens = []
    with open(path) as fh:
        for line in fh:
            if not line.strip():
                continue
            tokens.extend(int(t) for t in line.split())
    chars = {}
    i = 0
    n = len(tokens)
    while i + 1 < n:
        nc = tokens[i]
        length = tokens[i + 1]
        i += 2
        if nc <= 0 or length <= 0 or i + length > n:
            break
        vals = tokens[i:i + length]
        i += length
        extents = vals[:5]
        pts = []
        for k in range(5, length - 1, 2):
            pts.append((vals[k], vals[k + 1]))
        chars[nc] = (extents, pts)
    return chars


def write_bin(chars, path):
    """紧凑二进制布局:
      header: magic 'GPLF', u32 version, u32 count
      索引:   count * (u32 symbol, u32 offset)  (按 symbol 升序)
      数据:   每字符 i8[5] extents, u16 npts, npts * (i8 x, i8 y)
    """
    ids = sorted(chars)
    blobs = []
    for sid in ids:
        extents, pts = chars[sid]
        buf = bytearray(struct.pack("<5b", *[max(-128, min(127, v)) for v in extents]))
        buf += struct.pack("<H", len(pts))
        for x, y in pts:
            buf += struct.pack("<2b", max(-128, min(127, x)), max(-128, min(127, y)))
        blobs.append(bytes(buf))

    index_size = 4 + 8 + len(ids) * 8  # magic + (version,count) + 索引
    offsets = []
    cur = index_size
    for b in blobs:
        offsets.append(cur)
        cur += len(b)

    with open(path, "wb") as fh:
        fh.write(b"GPLF")
        fh.write(struct.pack("<II", 1, len(ids)))
        for sid, off in zip(ids, offsets):
            fh.write(struct.pack("<II", sid, off))
        for b in blobs:
            fh.write(b)
    return len(ids), cur


def parse_hershemap(path):
    """解析 grsymk.f 中的 HERSH(0:303, 1:4) 表。

    每行形如: DATA (HERSH(  0,K),K=1,4) / 841, 841, 841, 841/
    值 -1 表示该字体下此字符未定义, 记为 0。
    """
    text = open(path).read()
    pat = re.compile(r"DATA\s*\(HERSH\(\s*(\d+)\s*,K\),K=1,4\)\s*/([^/]*)/")
    table = {}
    for m in pat.finditer(text):
        idx = int(m.group(1))
        vals = [max(0, int(v)) for v in m.group(2).replace(",", " ").split()]
        if len(vals) == 4:
            table[idx] = vals
    missing = [k for k in range(304) if k not in table]
    if missing:
        print("警告: %d 个字符码缺失: %s" % (len(missing), missing[:10]), file=sys.stderr)
    for k in range(304):
        table.setdefault(k, [0, 0, 0, 0])
    return table


def write_rs(table, path):
    with open(path, "w") as fh:
        fh.write("//! 自动生成 —— 请勿手工编辑。\n")
        fh.write("//! 来源: PGPLOT 5.2 src/grsymk.f (GRSYMK 字符码->Hershey 符号号映射)\n\n")
        fh.write("/// 字体 1..4 (Normal/Roman/Italic/Script) x 字符码 0..303 -> Hershey 符号号\n")
        fh.write("pub const HERSHEY_MAP: [[u16; 4]; 304] = [\n")
        for code in range(304):
            f1, f2, f3, f4 = table[code]
            fh.write("    [%d, %d, %d, %d], // %d\n" % (f1, f2, f3, f4, code))
        fh.write("];\n")


def main():
    for p in (FONT_TXT, SYMK_F):
        if not os.path.exists(p):
            print("缺少输入文件: %s" % p, file=sys.stderr)
            return 1
    os.makedirs(ASSETS, exist_ok=True)
    os.makedirs(GEN, exist_ok=True)
    chars = parse_grfont(FONT_TXT)
    count, size = write_bin(chars, os.path.join(ASSETS, "grfont.bin"))
    print("grfont.bin: %d 个字形, %d 字节" % (count, size))
    table = parse_hershemap(SYMK_F)
    write_rs(table, os.path.join(GEN, "hershey_map.rs"))
    print("hershey_map.rs: 304 x 4 映射")
    return 0


if __name__ == "__main__":
    sys.exit(main())
