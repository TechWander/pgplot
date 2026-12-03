#!/usr/bin/env bash
# build.sh —— 编译并运行 Fortran demo。
# 依赖：gfortran、cargo。链接 Release 版 libpgpl_fortran.so，并使用
# crates/pgpl-fortran/fortran/pgplot.f90 里的 ISO_C_BINDING 显式接口模块。
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"   # demos/fortran
ROOT="$(cd "$HERE/../.." && pwd)"        # workspace 根
LIB="$ROOT/target/release"
MOD="$ROOT/crates/pgpl-fortran/fortran/pgplot.f90"

command -v gfortran >/dev/null 2>&1 || { echo "未找到 gfortran"; exit 1; }

if [ ! -e "$LIB/libpgpl_fortran.so" ]; then
  echo ">> 构建 Release 库 libpgpl_fortran.so"
  (cd "$ROOT" && cargo build -p pgpl-fortran --release)
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

echo ">> 编译 ISO_C_BINDING 模块"
gfortran -c "$MOD" -o "$WORK/pgplot_mod.o" -J "$WORK"

echo ">> 编译并链接 demo.f90"
gfortran "$WORK/pgplot_mod.o" "$HERE/demo.f90" -I "$WORK" \
  -L"$LIB" -lpgpl_fortran -Wl,-rpath,"$LIB" -o "$HERE/demo"

echo ">> 运行 demo"
LD_LIBRARY_PATH="$LIB" "$HERE/demo"
