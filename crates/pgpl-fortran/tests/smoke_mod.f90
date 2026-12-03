! smoke_mod.f90 —— 通过 `use pgplot` 显式接口（ISO_C_BINDING 模块）冒烟测试。
!! 覆盖：整数/逻辑/实数函数（pgopen/pgqask/pgrnd）、查询（pgqinf/pgqcol/
!! pgqci）、绘图原语（pgenv/pgline/pgpt/pgptxt/pgmtxt/pglab/pgbox）、属性
!! （pgsci/pgslw/pgsch/pgscf）、等值线（pgcons）、会话（pgclos）。
!! 同时校验函数式调用的寄存器返回约定在运行期正确。
program smoke_mod
  use pgplot
  use, intrinsic :: iso_c_binding
  implicit none
  integer(c_int)  :: ier, n, ncolr, nci, ci, ioff
  real(c_float)   :: x(101), y(101), rr
  character(len=80) :: dev, state
  integer         :: i, j
  real            :: t
  ! 等值线数据 20x20
  real(c_float)   :: a(20,20), c(4), tr(6)
  integer(c_int)  :: nc

  ! 生成正弦波
  n = 101
  do i = 1, 101
    t = real(i - 1) * 6.2831853 / 100.0
    x(i) = t
    y(i) = sin(t)
  end do

  ! 打开 PNG 设备（本移植约定：<路径>/<类型>）
  dev = '/tmp/pgpl_fortran_mod.png/PNG'
  ier = pgopen(dev)
  if (ier <= 0) then
    write (*, *) 'PGOPEN 失败, ier=', ier
    stop 1
  end if
  write (*, *) 'pgopen ->', ier

  ! 整数函数：pgqask（查询 ASK 开关）——先 pgask(1) 再应返回 1
  call pgask(1_c_int)
  n = pgqask()
  write (*, *) 'pgask(1) -> pgqask:', n
  if (n /= 1) then
    write (*, *) 'PGQASK 异常'
    stop 2
  end if
  call pgask(0_c_int)

  ! 实数函数：pgrnd（返回大于 x 的最小“整齐”数，nsub 为输出）
  rr = pgrnd(2.3_c_float, ioff)
  write (*, *) 'pgrnd(2.3) ->', rr, ' nsub=', ioff
  if (abs(rr - 5.0_c_float) > 1.0e-4 .or. ioff /= 5) then
    write (*, *) 'PGRND 结果错误'
    stop 3
  end if

  ! 属性设置（子程序，全按引用）
  call pgsci(2_c_int)
  call pgslw(3_c_int)
  call pgsch(1.2_c_float)
  call pgscf(1_c_int)

  ! 坐标系与绘图
  call pgenv(0.0_c_float, 6.28_c_float, -1.2_c_float, 1.2_c_float, &
             0_c_int, 0_c_int)
  call pgline(n, x, y)
  call pgpt(21_c_int, x, y, 1_c_int)
  call pgptxt(3.14_c_float, 0.9_c_float, 0.0_c_float, 0.5_c_float, &
              'sin(x) via pgplot.rs (module)')
  call pgmtxt('L', 8.0_c_float, 0.5_c_float, 0.5_c_float, 'Amplitude')

  ! 等值线：a(i,j)=sin(i/3)+cos(j/3)
  do i = 1, 20
    do j = 1, 20
      a(i, j) = sin(real(i) / 3.0) + cos(real(j) / 3.0)
    end do
  end do
  c(1) = -1.0_c_float
  c(2) = 0.0_c_float
  c(3) = 1.0_c_float
  c(4) = 2.0_c_float
  nc = 4
  tr = (/ 0.0_c_float, 1.0_c_float, 0.0_c_float, &
          0.0_c_float, 0.0_c_float, 1.0_c_float /)
  call pgcons(a, 20_c_int, 20_c_int, 1_c_int, 20_c_int, 1_c_int, 20_c_int, &
              c, nc, tr)

  ! 查询类
  call pgqcol(ncolr, nci)
  write (*, *) 'pgqcol ncolr=', ncolr, ' nci=', nci
  call pgqci(ci)
  write (*, *) 'pgqci ->', ci
  call pgqinf('STATE', state, ioff)
  write (*, *) 'pgqinf STATE =', trim(state)

  call pgclos()
  write (*, *) 'smoke_mod OK'
end program smoke_mod
