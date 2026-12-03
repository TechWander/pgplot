!> demo.f90 —— pgplot-rs 的 Fortran demo（与 Rust/C demo 等价的 2×2 面板图）。
!!
!! 通过 `use pgplot` 显式接口（ISO_C_BINDING 模块）调用与原版 PGPLOT 同名的
!! 例程：pgopen / pgsubp / pgenv / pgline / pgpt / pgptxt / pglabel / pgcons /
!! pggray / pgsci / pgslw / pgclos，落地 PNG。
!!
!! 构建/运行见同目录 build.sh。
program demo
  use pgplot
  use, intrinsic :: iso_c_binding
  implicit none
  integer(c_int), parameter :: NG = 40_c_int   ! 网格维度
  integer(c_int), parameter :: M  = 240_c_int  ! 曲线点数
  integer(c_int), parameter :: NP = 400_c_int  ! 散点数
  real(c_float),  parameter :: PI = 3.14159265_c_float

  character(len=64) :: dev
  integer(c_int)    :: ier
  integer(c_int)    :: i, j, k
  real(c_float)     :: a(NG, NG), tr(6), lev(9), zero(1)
  real(c_float)     :: xs(0:M), ys(0:M), yc(0:M), mx(13), my(13)
  real(c_float)     :: px(NP), py(NP)
  real(c_float)     :: s, xx, yy, t, r

  ! ---- 平滑测试场（列主序，供等值线 / 灰度图共用）----
  do j = 1, NG
    do i = 1, NG
      xx = real(i - 1, c_float) / real(NG - 1, c_float)
      yy = real(j - 1, c_float) / real(NG - 1, c_float)
      a(i, j) = sin(6.0_c_float * PI * xx) * cos(4.0_c_float * PI * yy)
    end do
  end do
  s = 1.0_c_float / real(NG - 1, c_float)
  tr = (/-s, s, 0.0_c_float, -s, 0.0_c_float, s/)
  do k = 1, 9
    lev(k) = real(k - 5, c_float) * 0.25_c_float
  end do
  zero(1) = 0.0_c_float

  ! ---- 打开设备（本移植约定：<路径>/<类型>）----
  dev = '/tmp/pgpl_fortran_demo.png/PNG'
  ier = pgopen(dev)
  if (ier <= 0) then
    write (*, *) 'PGOPEN 失败, ier=', ier
    stop 1
  end if

  call pgsubp(2_c_int, 2_c_int)   ! 之后 4 次 pgenv 自动填满 TL,TR,BL,BR

  ! ---- 面板 TL：正弦 / 余弦 + 稀疏散点 + 轴标签 ----
  do i = 0, M
    t = real(i, c_float) * 6.2831853_c_float / real(M, c_float)
    xs(i) = t
    ys(i) = sin(t)
    yc(i) = cos(t)
  end do
  call pgenv(0.0_c_float, 6.2831853_c_float, -1.2_c_float, 1.2_c_float, &
              0_c_int, 0_c_int)
  call pgslw(2_c_int)
  call pgsci(2_c_int)
  call pgline(M + 1_c_int, xs, ys)
  call pgslw(1_c_int)
  call pgsci(3_c_int)
  call pgline(M + 1_c_int, xs, yc)
  do k = 1, 13
    mx(k) = xs((k - 1) * 20)
    my(k) = ys((k - 1) * 20)
  end do
  call pgsci(4_c_int)
  call pgpt(13_c_int, mx, my, 1_c_int)
  call pgsci(1_c_int)
  call pglabel('\gq\gr (rad)', 'sin \gq, cos \gq', 'Fortran \fIdemo')
  call pgptxt(3.14_c_float, 1.05_c_float, 0.0_c_float, 0.5_c_float, &
              '\fIpgplot\fr via Fortran')

  ! ---- 面板 TR：等值线 ----
  call pgenv(0.0_c_float, 1.0_c_float, 0.0_c_float, 1.0_c_float, 0_c_int, 0_c_int)
  call pgsci(1_c_int)
  call pgcons(a, NG, NG, 1_c_int, NG, 1_c_int, NG, lev, 9_c_int, tr)
  call pgptxt(0.5_c_float, 1.02_c_float, 0.0_c_float, 0.5_c_float, 'Contour')

  ! ---- 面板 BL：灰度图像 + 零等值线 ----
  call pgenv(0.0_c_float, 1.0_c_float, 0.0_c_float, 1.0_c_float, 0_c_int, 0_c_int)
  call pggray(a, NG, NG, 1_c_int, NG, 1_c_int, NG, 1.0_c_float, 0.0_c_float, tr)
  call pgsci(2_c_int)
  call pgcons(a, NG, NG, 1_c_int, NG, 1_c_int, NG, zero, 1_c_int, tr)
  call pgsci(1_c_int)

  ! ---- 面板 BR：伪随机散点簇（GLSL 风格哈希，避免整型溢出）----
  do i = 1, NP
    r = sin(real(i, c_float) * 12.9898_c_float) * 43758.5453_c_float
    px(i) = (r - floor(r)) * 5.0_c_float - 2.5_c_float
    r = sin(real(i, c_float) * 78.233_c_float) * 43758.5453_c_float
    py(i) = (r - floor(r)) * 5.0_c_float - 2.5_c_float
  end do
  call pgenv(-3.0_c_float, 3.0_c_float, -3.0_c_float, 3.0_c_float, 0_c_int, 0_c_int)
  call pgsci(6_c_int)
  call pgpt(NP, px, py, -1_c_int)
  call pgsci(1_c_int)

  call pgclos()
  write (*, *) 'Fortran demo OK: /tmp/pgpl_fortran_demo.png'
end program demo
