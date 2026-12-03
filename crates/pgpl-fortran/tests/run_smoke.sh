#!/usr/bin/env bash
# run_smoke.sh —— 编译并运行 Fortran 冒烟测试（显式模块 + 隐式接口）。
# 依赖：gfortran、已 `cargo build -p pgpl-fortran --release` 产出 libpgpl_fortran.so。
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"          # crates/pgpl-fortran/tests
CRATE="$(dirname "$HERE")"                      # crates/pgpl-fortran
ROOT="$(cd "$CRATE/../.." && pwd)"              # workspace 根
LIB="$ROOT/target/release"
OUT="$(mktemp -d)"
trap 'rm -rf "$OUT"' EXIT

if [ ! -e "$LIB/libpgpl_fortran.so" ]; then
  echo ">> 先构建 Release 库"
  (cd "$ROOT" && cargo build -p pgpl-fortran --release)
fi

echo ">> 编译 ISO_C_BINDING 模块 pgplot.f90"
gfortran -c "$CRATE/fortran/pgplot.f90" -o "$OUT/pgplot_mod.o" -J "$OUT"

echo ">> 编译并链接 显式模块测试 smoke_mod.f90"
gfortran "$OUT/pgplot_mod.o" "$HERE/smoke_mod.f90" -I "$OUT" \
  -L"$LIB" -lpgpl_fortran -Wl,-rpath,"$LIB" -o "$OUT/smoke_mod"

echo ">> 编译并链接 隐式接口测试 smoke_impl.f"
gfortran "$HERE/smoke_impl.f" \
  -L"$LIB" -lpgpl_fortran -Wl,-rpath,"$LIB" -o "$OUT/smoke_impl"

rm -f /tmp/pgpl_fortran_mod.png /tmp/pgpl_fortran_impl.png

echo ">> 运行 smoke_mod"
LD_LIBRARY_PATH="$LIB" "$OUT/smoke_mod"
echo ">> 运行 smoke_impl"
LD_LIBRARY_PATH="$LIB" "$OUT/smoke_impl"

echo ">> 校验 PNG 产物"
for f in /tmp/pgpl_fortran_mod.png /tmp/pgpl_fortran_impl.png; do
  if [ -s "$f" ] && file "$f" | grep -qi 'PNG image'; then
    echo "OK  $f  ($(stat -c%s "$f") bytes)"
  else
    echo "FAIL $f"; exit 1
  fi
done
echo "全部 Fortran 冒烟测试通过。"
