#!/usr/bin/env bash
# build.sh —— 编译并运行 C demo，链接 Release 版 libpgpl_ffi.so。
# 依赖：C 编译器（cc/gcc/clang）、cargo。
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"   # demos/c
ROOT="$(cd "$HERE/../.." && pwd)"       # workspace 根
LIB="$ROOT/target/release"
INC="$ROOT/crates/pgpl-ffi/include"

CC="${CC:-cc}"
command -v "$CC" >/dev/null 2>&1 || CC=gcc
command -v "$CC" >/dev/null 2>&1 || { echo "未找到 C 编译器"; exit 1; }

if [ ! -e "$LIB/libpgpl_ffi.so" ]; then
  echo ">> 构建 Release 共享库 libpgpl_ffi.so"
  (cd "$ROOT" && cargo build -p pgpl-ffi --release)
fi

echo ">> 编译 demo.c"
"$CC" -O2 "$HERE/demo.c" -I "$INC" -L "$LIB" -lpgpl_ffi -lm \
  -Wl,-rpath,"$LIB" -o "$HERE/demo"

echo ">> 运行 demo"
LD_LIBRARY_PATH="$LIB" "$HERE/demo"
