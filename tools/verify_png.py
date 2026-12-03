#!/usr/bin/env python3
"""校验 pgpl-core 生成的 PNG：解析块、解压 IDAT、反滤波、统计像素。

用法: python3 tools/verify_png.py <file.png> [--dump prefix]
仅依赖标准库（zlib / struct / binascii），不需要 PIL。
"""
import binascii
import collections
import struct
import sys
import zlib


def chunks(path):
    with open(path, "rb") as fh:
        data = fh.read()
    sig = b"\x89PNG\r\n\x1a\n"
    if data[:8] != sig:
        raise SystemExit("BAD SIGNATURE")
    i = 8
    out = []
    while i < len(data):
        (n,) = struct.unpack(">I", data[i:i + 4])
        ty = data[i + 4:i + 8]
        payload = data[i + 8:i + 8 + n]
        (crc,) = struct.unpack(">I", data[i + 8 + n:i + 12 + n])
        if crc != binascii.crc32(ty + payload) & 0xFFFFFFFF:
            raise SystemExit("BAD CRC in chunk " + ty.decode())
        out.append((ty.decode("latin1"), payload))
        i += 12 + n
    return out


def unfilter(raw, w, h, bpp, stride):
    prev = bytearray(stride)
    rows = []
    pos = 0
    for _ in range(h):
        ft = raw[pos]
        pos += 1
        line = bytearray(raw[pos:pos + stride])
        pos += stride
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            f = ft
            if f == 1:
                line[x] = (line[x] + a) & 0xFF
            elif f == 2:
                line[x] = (line[x] + b) & 0xFF
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 0xFF
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[x] = (line[x] + pr) & 0xFF
            elif f != 0:
                raise SystemExit("BAD FILTER TYPE %d" % f)
        rows.append(line)
        prev = line
    if pos != len(raw):
        raise SystemExit("TRAILING DATA IN IDAT")
    return rows


def main():
    path = sys.argv[1]
    cs = chunks(path)
    names = [c[0] for c in cs]
    print("chunks:", " ".join(names))
    if names[0] != "IHDR" or names[-1] != "IEND":
        raise SystemExit("BAD CHUNK ORDER")
    ihdr = dict((k, v) for k, v in zip(
        ["w", "h", "depth", "color", "comp", "filt", "interlace"],
        struct.unpack(">IIBBBBB", cs[0][1])))
    print("IHDR:", ihdr)
    if ihdr["depth"] != 8 or ihdr["interlace"] != 0:
        raise SystemExit("UNSUPPORTED IHDR")
    nch = {2: 3, 3: 1, 6: 4}[ihdr["color"]]
    idat = b"".join(p for t, p in cs if t == "IDAT")
    raw = zlib.decompress(idat)
    print("idat bytes:", len(idat), "inflated:", len(raw), "ratio: %.2f" %
          (len(raw) / max(1, len(idat))))
    stride = ihdr["w"] * nch
    if len(raw) != (stride + 1) * ihdr["h"]:
        raise SystemExit("BAD IDAT LENGTH %d != %d" % (len(raw), (stride + 1) * ihdr["h"]))
    rows = unfilter(raw, ihdr["w"], ihdr["h"], nch, stride)
    pal = None
    if ihdr["color"] == 3:
        plte = [p for t, p in cs if t == "PLTE"]
        if not plte:
            raise SystemExit("PALETTE IMAGE WITHOUT PLTE")
        pal = plte[0]
    stats = collections.Counter()
    nonzero = 0
    for y, row in enumerate(rows):
        for x in range(ihdr["w"]):
            if ihdr["color"] == 3:
                idx = row[x]
                px = tuple(pal[idx * 3:idx * 3 + 3])
            else:
                px = tuple(row[x * nch:x * nch + 3])
            stats[px] += 1
            if px != (0, 0, 0):
                nonzero += 1
    print("distinct colors:", len(stats), "non-black pixels:", nonzero)
    top = stats.most_common(6)
    print("top colors:", top)
    total = ihdr["w"] * ihdr["h"]
    h = 0
    for row in rows:
        h = (h * 31 + sum(row)) & 0xFFFFFFFF
    print("row checksum:", hex(h))
    if "--dump" in sys.argv:
        pref = sys.argv[sys.argv.index("--dump") + 1]
        for i, row in enumerate(rows):
            print("%3d %s" % (i, bytes(row).hex()))
    print("OK")


if __name__ == "__main__":
    main()
