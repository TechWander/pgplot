!> pgplot.f90 —— pgplot-rs 的现代 Fortran（ISO_C_BINDING）显式接口模块。
!!
!! 本模块为 `libpgpl_fortran` 导出的传统 Fortran ABI 符号提供显式
!! interface，使 F90/F2008 程序可以在编译期检查参数类型与个数。
!!
!! 约定（与 gfortran 原生 g77 F77 ABI 一致，见 crate 文档）：
!!   - 全部实参按引用传递，dummy 即用户变量，无需 %VAL/%REF；
!!   - 字符实参的隐藏长度由编译器自动追加（对应 Rust 侧 `isize`
!!     形参），因此接口里不写 `LEN_*`；
!!   - 返回 INTEGER/LOGICAL/REAL 的函数（PGOPEN/PGBEG/PGBEGIN/
!!     PGCURS/PGBAND/PGNCUR/PGOLIN/PGCURSE/PGNCURSE/PGNOTO/PGRND）
!!     声明为 function，结果经寄存器返回（gfortran 与 C 相同），
!!     因此用户可直接写 `IER = PGOPEN(DEV)` 等函数式调用；
!!   - 过程名不加 BIND(C)，交由 gfortran 默认改名为 `<name>_` 链接到
!!     libpgpl_fortran 导出的符号。
!!
!! 链接：`-lpgpl_fortran`（或直接把 cdylib/staticlib 放到链接路径）。
!! 若只需隐式接口（老式 .f 源码），本文件可略过，同名符号亦可直接链接。
module pgplot
  use, intrinsic :: iso_c_binding
  implicit none
  private

  !---------------------------------------------------------------------
  ! 设备与会话管理
  !---------------------------------------------------------------------
  public :: pgopen, pgbeg, pgbegin, pgclos, pgend, pgslct, pgqid
  public :: pgpage, pgadvance, pgeras, pgask, pgbbuf, pgebuf, pgupdt
  public :: pgldev, pgqndt, pgqdt, pgapp, pgqask

  interface
     !> IER = PGOPEN(DEVICE)：打开设备，返回设备标识（<=0 失败）。
     function pgopen(dev) result(ier)
       import :: c_int, c_char
       integer(c_int) :: ier
       character(kind=c_char, len=*), intent(in) :: dev
     end function pgopen
  end interface

  interface
     !> IER = PGBEG(UNIT, TYPE, NX, NY)
     function pgbeg(unit, typ, nx, ny) result(ier)
       import :: c_int, c_char
       integer(c_int) :: ier
       integer(c_int), intent(in) :: unit
       character(kind=c_char, len=*), intent(in) :: typ
       integer(c_int), intent(in) :: nx, ny
     end function pgbeg
  end interface

  interface
     !> IER = PGBEGIN(UNIT, TYPE, NX, NY)（旧式别名）
     function pgbegin(unit, typ, nx, ny) result(ier)
       import :: c_int, c_char
       integer(c_int) :: ier
       integer(c_int), intent(in) :: unit
       character(kind=c_char, len=*), intent(in) :: typ
       integer(c_int), intent(in) :: nx, ny
     end function pgbegin
  end interface

  interface
     subroutine pgclos()
     end subroutine pgclos
  end interface

  interface
     subroutine pgend()
     end subroutine pgend
  end interface

  interface
     subroutine pgslct(identifier)
       import :: c_int
       integer(c_int), intent(in) :: identifier
     end subroutine pgslct
  end interface

  interface
     subroutine pgqid(identifier)
       import :: c_int
       integer(c_int), intent(out) :: identifier
     end subroutine pgqid
  end interface

  interface
     subroutine pgpage()
     end subroutine pgpage
  end interface

  interface
     subroutine pgadvance()
     end subroutine pgadvance
  end interface

  interface
     subroutine pgeras()
     end subroutine pgeras
  end interface

  interface
     subroutine pgask(flag)
       import :: c_int
       integer(c_int), intent(in) :: flag
     end subroutine pgask
  end interface

  interface
     subroutine pgbbuf()
     end subroutine pgbbuf
  end interface

  interface
     subroutine pgebuf()
     end subroutine pgebuf
  end interface

  interface
     subroutine pgupdt()
     end subroutine pgupdt
  end interface

  interface
     subroutine pgldev()
     end subroutine pgldev
  end interface

  interface
     !> N：已注册设备类型数
     subroutine pgqndt(n)
       import :: c_int
       integer(c_int), intent(out) :: n
     end subroutine pgqndt
  end interface

  interface
     !> 第 N 种设备类型：TYPE/DESCR 为定长字符变量，INTER/=0 可交互
     subroutine pgqdt(n, type, descr, inter)
       import :: c_int, c_char
       integer(c_int), intent(in) :: n
       character(kind=c_char, len=*), intent(out) :: type
       character(kind=c_char, len=*), intent(out) :: descr
       integer(c_int), intent(out) :: inter
     end subroutine pgqdt
  end interface

  interface
     !> 追加输出设备（多设备同绘）
     subroutine pgapp(name)
       import :: c_char
       character(kind=c_char, len=*), intent(in) :: name
     end subroutine pgapp
  end interface

  interface
     !> 查询面板前进确认开关 ASK（0/1；本移植扩展，整数函数寄存器返回）
     function pgqask() result(n)
       import :: c_int
       integer(c_int) :: n
     end function pgqask
  end interface

  !---------------------------------------------------------------------
  ! 坐标系统与标签
  !---------------------------------------------------------------------
  public :: pgenv, pgsvp, pgvsiz, pgvstd, pgswin, pgqwin, pgwnad
  public :: pgsubp, pgpani, pgpanl, pgpap, pgqvp, pgqvsz, pgqsubp
  public :: pgqpan, pgqpap, pgscrl, pgetxt, pgvasp, pgsize
  public :: pgvport, pgvsize, pgvstand, pgwindow
  public :: pglab, pglabel, pgmtxt, pgmtext, pgptxt, pgptext, pgnote
  public :: pgbox, pgtbox, pgaxis, pgtick

  interface
     subroutine pgenv(xmin, xmax, ymin, ymax, just, axis)
       import :: c_int, c_float
       real(c_float), intent(in) :: xmin, xmax, ymin, ymax
       integer(c_int), intent(in) :: just, axis
     end subroutine pgenv
  end interface

  interface
     subroutine pgsvp(xleft, xright, ybot, ytop)
       import :: c_float
       real(c_float), intent(in) :: xleft, xright, ybot, ytop
     end subroutine pgsvp
  end interface

  interface
     subroutine pgvsiz(xleft, xright, ybot, ytop)
       import :: c_float
       real(c_float), intent(in) :: xleft, xright, ybot, ytop
     end subroutine pgvsiz
  end interface

  interface
     subroutine pgvstd()
     end subroutine pgvstd
  end interface

  interface
     subroutine pgswin(x1, x2, y1, y2)
       import :: c_float
       real(c_float), intent(in) :: x1, x2, y1, y2
     end subroutine pgswin
  end interface

  interface
     subroutine pgqwin(x1, x2, y1, y2)
       import :: c_float
       real(c_float), intent(out) :: x1, x2, y1, y2
     end subroutine pgqwin
  end interface

  interface
     subroutine pgwnad(x1, x2, y1, y2)
       import :: c_float
       real(c_float), intent(in) :: x1, x2, y1, y2
     end subroutine pgwnad
  end interface

  interface
     subroutine pgsubp(nxsub, nysub)
       import :: c_int
       integer(c_int), intent(in) :: nxsub, nysub
     end subroutine pgsubp
  end interface

  interface
     subroutine pgpani(nxc, nyc)
       import :: c_int
       integer(c_int), intent(in) :: nxc, nyc
     end subroutine pgpani
  end interface

  interface
     subroutine pgpanl(ix, iy)
       import :: c_int
       integer(c_int), intent(in) :: ix, iy
     end subroutine pgpanl
  end interface

  interface
     subroutine pgpap(width, aspect)
       import :: c_float
       real(c_float), intent(in) :: width, aspect
     end subroutine pgpap
  end interface

  interface
     subroutine pgqvp(units, x1, x2, y1, y2)
       import :: c_int, c_float
       integer(c_int), intent(in) :: units
       real(c_float), intent(out) :: x1, x2, y1, y2
     end subroutine pgqvp
  end interface

  interface
     subroutine pgqvsz(units, x1, x2, y1, y2)
       import :: c_int, c_float
       integer(c_int), intent(in) :: units
       real(c_float), intent(out) :: x1, x2, y1, y2
     end subroutine pgqvsz
  end interface

  interface
     subroutine pgqsubp(nx, ny)
       import :: c_int
       integer(c_int), intent(out) :: nx, ny
     end subroutine pgqsubp
  end interface

  interface
     subroutine pgqpan(nx1, nx2, ny1, ny2)
       import :: c_int
       integer(c_int), intent(out) :: nx1, nx2, ny1, ny2
     end subroutine pgqpan
  end interface

  interface
     subroutine pgqpap(width, aspect)
       import :: c_float
       real(c_float), intent(out) :: width, aspect
     end subroutine pgqpap
  end interface

  interface
     subroutine pgscrl(dx, dy)
       import :: c_float
       real(c_float), intent(in) :: dx, dy
     end subroutine pgscrl
  end interface

  interface
     subroutine pgetxt()
     end subroutine pgetxt
  end interface

  interface
     !> 等比例视口（本移植名）
     subroutine pgvasp(xleft, xright, ybot, ytop)
       import :: c_float
       real(c_float), intent(in) :: xleft, xright, ybot, ytop
     end subroutine pgvasp
  end interface

  interface
     !> PGSIZE(WIDTH,HEIGHT,SHIFTX,SHIFTY,DUMMY)：过时例程
     subroutine pgsize(width, height, shiftx, shifty, dummy)
       import :: c_float
       real(c_float), intent(in) :: width, height, shiftx, shifty, dummy
     end subroutine pgsize
  end interface

  interface
     subroutine pgvport(xleft, xright, ybot, ytop)
       import :: c_float
       real(c_float), intent(in) :: xleft, xright, ybot, ytop
     end subroutine pgvport
  end interface

  interface
     subroutine pgvsize(xleft, xright, ybot, ytop)
       import :: c_float
       real(c_float), intent(in) :: xleft, xright, ybot, ytop
     end subroutine pgvsize
  end interface

  interface
     subroutine pgvstand()
     end subroutine pgvstand
  end interface

  interface
     subroutine pgwindow(x1, x2, y1, y2)
       import :: c_float
       real(c_float), intent(in) :: x1, x2, y1, y2
     end subroutine pgwindow
  end interface

  interface
     subroutine pglab(xlbl, ylbl, txlbl)
       import :: c_char
       character(kind=c_char, len=*), intent(in) :: xlbl, ylbl, txlbl
     end subroutine pglab
  end interface

  interface
     subroutine pglabel(xlbl, ylbl, txlbl)
       import :: c_char
       character(kind=c_char, len=*), intent(in) :: xlbl, ylbl, txlbl
     end subroutine pglabel
  end interface

  interface
     subroutine pgmtxt(side, disp, coord, fjust, text)
       import :: c_float, c_char
       character(kind=c_char, len=*), intent(in) :: side
       real(c_float), intent(in) :: disp, coord, fjust
       character(kind=c_char, len=*), intent(in) :: text
     end subroutine pgmtxt
  end interface

  interface
     subroutine pgmtext(side, disp, coord, fjust, text)
       import :: c_float, c_char
       character(kind=c_char, len=*), intent(in) :: side
       real(c_float), intent(in) :: disp, coord, fjust
       character(kind=c_char, len=*), intent(in) :: text
     end subroutine pgmtext
  end interface

  interface
     subroutine pgptxt(x, y, angle, fjust, text)
       import :: c_float, c_char
       real(c_float), intent(in) :: x, y, angle, fjust
       character(kind=c_char, len=*), intent(in) :: text
     end subroutine pgptxt
  end interface

  interface
     subroutine pgptext(x, y, angle, fjust, text)
       import :: c_float, c_char
       real(c_float), intent(in) :: x, y, angle, fjust
       character(kind=c_char, len=*), intent(in) :: text
     end subroutine pgptext
  end interface

  interface
     subroutine pgnote(x, y, text)
       import :: c_float, c_char
       real(c_float), intent(in) :: x, y
       character(kind=c_char, len=*), intent(in) :: text
     end subroutine pgnote
  end interface

  interface
     subroutine pgbox(xopt, xtick, nxsub, yopt, ytick, nysub)
       import :: c_int, c_float, c_char
       character(kind=c_char, len=*), intent(in) :: xopt, yopt
       real(c_float), intent(in) :: xtick, ytick
       integer(c_int), intent(in) :: nxsub, nysub
     end subroutine pgbox
  end interface

  interface
     subroutine pgtbox(xopt, xtick, nxsub, yopt, ytick, nysub)
       import :: c_int, c_float, c_char
       character(kind=c_char, len=*), intent(in) :: xopt, yopt
       real(c_float), intent(in) :: xtick, ytick
       integer(c_int), intent(in) :: nxsub, nysub
     end subroutine pgtbox
  end interface

  interface
     subroutine pgaxis(opt, x1, y1, x2, y2, v1, v2, step, nsub, &
                       dmajl, dmajr, fmin, disp, orient)
       import :: c_int, c_float, c_char
       character(kind=c_char, len=*), intent(in) :: opt
       real(c_float), intent(in) :: x1, y1, x2, y2, v1, v2, step
       integer(c_int), intent(in) :: nsub
       real(c_float), intent(in) :: dmajl, dmajr, fmin, disp, orient
     end subroutine pgaxis
  end interface

  interface
     subroutine pgtick(x1, y1, x2, y2, v, tikl, tikr, disp, orient, str)
       import :: c_float, c_char
       real(c_float), intent(in) :: x1, y1, x2, y2, v, tikl, tikr, disp, orient
       character(kind=c_char, len=*), intent(in) :: str
     end subroutine pgtick
  end interface

  !---------------------------------------------------------------------
  ! 画图原语
  !---------------------------------------------------------------------
  public :: pgmove, pgdraw, pgline, pgpt, pgpt1, pgpoint, pgpnts
  public :: pgpoly, pgarro, pgcirc, pgrect, pgtext
  public :: pgerr1, pgerrb, pgerrx, pgerry, pgbin, pghist
  public :: pgsave, pgunsa, pgiden

  interface
     subroutine pgmove(x, y)
       import :: c_float
       real(c_float), intent(in) :: x, y
     end subroutine pgmove
  end interface

  interface
     subroutine pgdraw(x, y)
       import :: c_float
       real(c_float), intent(in) :: x, y
     end subroutine pgdraw
  end interface

  interface
     subroutine pgline(n, xpt, ypt)
       import :: c_int, c_float
       integer(c_int), intent(in) :: n
       real(c_float), intent(in) :: xpt(*), ypt(*)
     end subroutine pgline
  end interface

  interface
     subroutine pgpt(n, xpt, ypt, symbol)
       import :: c_int, c_float
       integer(c_int), intent(in) :: n, symbol
       real(c_float), intent(in) :: xpt(*), ypt(*)
     end subroutine pgpt
  end interface

  interface
     subroutine pgpt1(xpt, ypt, symbol)
       import :: c_int, c_float
       real(c_float), intent(in) :: xpt, ypt
       integer(c_int), intent(in) :: symbol
     end subroutine pgpt1
  end interface

  interface
     subroutine pgpoint(n, xpt, ypt, symbol)
       import :: c_int, c_float
       integer(c_int), intent(in) :: n, symbol
       real(c_float), intent(in) :: xpt(*), ypt(*)
     end subroutine pgpoint
  end interface

  interface
     subroutine pgpnts(n, x, y, symbol, ns)
       import :: c_int, c_float
       integer(c_int), intent(in) :: n, ns
       real(c_float), intent(in) :: x(*), y(*)
       integer(c_int), intent(in) :: symbol(*)
     end subroutine pgpnts
  end interface

  interface
     subroutine pgpoly(n, xpt, ypt)
       import :: c_int, c_float
       integer(c_int), intent(in) :: n
       real(c_float), intent(in) :: xpt(*), ypt(*)
     end subroutine pgpoly
  end interface

  interface
     subroutine pgarro(x1, y1, x2, y2)
       import :: c_float
       real(c_float), intent(in) :: x1, y1, x2, y2
     end subroutine pgarro
  end interface

  interface
     subroutine pgcirc(xcent, ycent, radius)
       import :: c_float
       real(c_float), intent(in) :: xcent, ycent, radius
     end subroutine pgcirc
  end interface

  interface
     subroutine pgrect(x1, x2, y1, y2)
       import :: c_float
       real(c_float), intent(in) :: x1, x2, y1, y2
     end subroutine pgrect
  end interface

  interface
     subroutine pgtext(x, y, text)
       import :: c_float, c_char
       real(c_float), intent(in) :: x, y
       character(kind=c_char, len=*), intent(in) :: text
     end subroutine pgtext
  end interface

  interface
     subroutine pgerr1(dir, x, y, e, t)
       import :: c_int, c_float
       integer(c_int), intent(in) :: dir
       real(c_float), intent(in) :: x, y, e, t
     end subroutine pgerr1
  end interface

  interface
     subroutine pgerrb(dir, n, xpt, ypt, e, t)
       import :: c_int, c_float
       integer(c_int), intent(in) :: dir, n
       real(c_float), intent(in) :: xpt(*), ypt(*), e(*), t
     end subroutine pgerrb
  end interface

  interface
     subroutine pgerrx(n, x1, x2, y, t)
       import :: c_int, c_float
       integer(c_int), intent(in) :: n
       real(c_float), intent(in) :: x1(*), x2(*), y(*), t
     end subroutine pgerrx
  end interface

  interface
     subroutine pgerry(n, x, y1, y2, t)
       import :: c_int, c_float
       integer(c_int), intent(in) :: n
       real(c_float), intent(in) :: x(*), y1(*), y2(*), t
     end subroutine pgerry
  end interface

  interface
     subroutine pgbin(n, xpt, data, center)
       import :: c_int, c_float
       integer(c_int), intent(in) :: n, center
       real(c_float), intent(in) :: xpt(*), data(*)
     end subroutine pgbin
  end interface

  interface
     subroutine pghist(n, data, datmin, datmax, nbin, pgflag)
       import :: c_int, c_float
       integer(c_int), intent(in) :: n, nbin, pgflag
       real(c_float), intent(in) :: data(*), datmin, datmax
     end subroutine pghist
  end interface

  interface
     subroutine pgsave()
     end subroutine pgsave
  end interface

  interface
     subroutine pgunsa()
     end subroutine pgunsa
  end interface

  interface
     subroutine pgiden()
     end subroutine pgiden
  end interface

  !---------------------------------------------------------------------
  ! 属性与颜色
  !---------------------------------------------------------------------
  public :: pgsci, pgqci, pgslw, pgqlw, pgsls, pgqls, pgsch, pgqch
  public :: pgscf, pgqcf, pgsfs, pgqfs, pgshs, pgqhs, pgsah, pgqah
  public :: pgscir, pgqcir, pgstbg, pgqtbg, pgsclp, pgqclp, pgscrn
  public :: pgqcol, pgscr, pgqcr, pgshls, pgsitf, pgqitf, pgctab
  public :: pgsetc, pgqpos, pglen, pgnumb, pgrnd, pgrnge, pgqcs

  interface
     subroutine pgsci(ci)
       import :: c_int
       integer(c_int), intent(in) :: ci
     end subroutine pgsci
  end interface

  interface
     subroutine pgqci(ci)
       import :: c_int
       integer(c_int), intent(out) :: ci
     end subroutine pgqci
  end interface

  interface
     subroutine pgslw(lw)
       import :: c_int
       integer(c_int), intent(in) :: lw
     end subroutine pgslw
  end interface

  interface
     subroutine pgqlw(lw)
       import :: c_int
       integer(c_int), intent(out) :: lw
     end subroutine pgqlw
  end interface

  interface
     subroutine pgsls(ls)
       import :: c_int
       integer(c_int), intent(in) :: ls
     end subroutine pgsls
  end interface

  interface
     subroutine pgqls(ls)
       import :: c_int
       integer(c_int), intent(out) :: ls
     end subroutine pgqls
  end interface

  interface
     subroutine pgsch(size)
       import :: c_float
       real(c_float), intent(in) :: size
     end subroutine pgsch
  end interface

  interface
     subroutine pgqch(size)
       import :: c_float
       real(c_float), intent(out) :: size
     end subroutine pgqch
  end interface

  interface
     subroutine pgscf(font)
       import :: c_int
       integer(c_int), intent(in) :: font
     end subroutine pgscf
  end interface

  interface
     subroutine pgqcf(font)
       import :: c_int
       integer(c_int), intent(out) :: font
     end subroutine pgqcf
  end interface

  interface
     subroutine pgsfs(fs)
       import :: c_int
       integer(c_int), intent(in) :: fs
     end subroutine pgsfs
  end interface

  interface
     subroutine pgqfs(fs)
       import :: c_int
       integer(c_int), intent(out) :: fs
     end subroutine pgqfs
  end interface

  interface
     subroutine pgshs(angle, sepn, phase)
       import :: c_float
       real(c_float), intent(in) :: angle, sepn, phase
     end subroutine pgshs
  end interface

  interface
     subroutine pgqhs(angle, sepn, phase)
       import :: c_float
       real(c_float), intent(out) :: angle, sepn, phase
     end subroutine pgqhs
  end interface

  interface
     subroutine pgsah(fs, ang, barb)
       import :: c_int, c_float
       integer(c_int), intent(in) :: fs
       real(c_float), intent(in) :: ang, barb
     end subroutine pgsah
  end interface

  interface
     subroutine pgqah(fs, ang, barb)
       import :: c_int, c_float
       integer(c_int), intent(out) :: fs
       real(c_float), intent(out) :: ang, barb
     end subroutine pgqah
  end interface

  interface
     subroutine pgscir(ilow, ihigh)
       import :: c_int
       integer(c_int), intent(in) :: ilow, ihigh
     end subroutine pgscir
  end interface

  interface
     subroutine pgqcir(ilow, ihigh)
       import :: c_int
       integer(c_int), intent(out) :: ilow, ihigh
     end subroutine pgqcir
  end interface

  interface
     subroutine pgstbg(tbci)
       import :: c_int
       integer(c_int), intent(in) :: tbci
     end subroutine pgstbg
  end interface

  interface
     subroutine pgqtbg(tbci)
       import :: c_int
       integer(c_int), intent(out) :: tbci
     end subroutine pgqtbg
  end interface

  interface
     subroutine pgsclp(state)
       import :: c_int
       integer(c_int), intent(in) :: state
     end subroutine pgsclp
  end interface

  interface
     subroutine pgqclp(state)
       import :: c_int
       integer(c_int), intent(out) :: state
     end subroutine pgqclp
  end interface

  interface
     subroutine pgscrn(ci, name, ier)
       import :: c_int, c_char
       integer(c_int), intent(in) :: ci
       character(kind=c_char, len=*), intent(in) :: name
       integer(c_int), intent(out) :: ier
     end subroutine pgscrn
  end interface

  interface
     subroutine pgqcol(ncolr, nci)
       import :: c_int
       integer(c_int), intent(out) :: ncolr, nci
     end subroutine pgqcol
  end interface

  interface
     subroutine pgscr(ci, cr, cg, cb)
       import :: c_int, c_float
       integer(c_int), intent(in) :: ci
       real(c_float), intent(in) :: cr, cg, cb
     end subroutine pgscr
  end interface

  interface
     subroutine pgqcr(ci, cr, cg, cb)
       import :: c_int, c_float
       integer(c_int), intent(in) :: ci
       real(c_float), intent(out) :: cr, cg, cb
     end subroutine pgqcr
  end interface

  interface
     subroutine pgshls(ci, ch, cl, cs)
       import :: c_int, c_float
       integer(c_int), intent(in) :: ci
       real(c_float), intent(in) :: ch, cl, cs
     end subroutine pgshls
  end interface

  interface
     subroutine pgsitf(itf)
       import :: c_int
       integer(c_int), intent(in) :: itf
     end subroutine pgsitf
  end interface

  interface
     subroutine pgqitf(itf)
       import :: c_int
       integer(c_int), intent(out) :: itf
     end subroutine pgqitf
  end interface

  interface
     subroutine pgctab(lr, lg, lb, nc, contra, bright)
       import :: c_int, c_float
       real(c_float), intent(in) :: lr(*), lg(*), lb(*)
       integer(c_int), intent(in) :: nc
       real(c_float), intent(in) :: contra, bright
     end subroutine pgctab
  end interface

  interface
     subroutine pgsetc(size)
       import :: c_float
       real(c_float), intent(in) :: size
     end subroutine pgsetc
  end interface

  interface
     subroutine pgqpos(xpos, ypos)
       import :: c_float
       real(c_float), intent(out) :: xpos, ypos
     end subroutine pgqpos
  end interface

  interface
     !> PGLEN：STRING 为字符变量（输入），XLEN/YLEN 输出
     subroutine pglen(units, string, xlen, ylen)
       import :: c_int, c_float, c_char
       integer(c_int), intent(in) :: units
       character(kind=c_char, len=*), intent(in) :: string
       real(c_float), intent(out) :: xlen, ylen
     end subroutine pglen
  end interface

  interface
     !> PGNUMB：STRING 为定长字符变量（输出），NC 为实际字符数
     subroutine pgnumb(mm, pp, form, string, nc)
       import :: c_int, c_char
       integer(c_int), intent(in) :: mm, pp, form
       character(kind=c_char, len=*), intent(out) :: string
       integer(c_int), intent(out) :: nc
     end subroutine pgnumb
  end interface

  interface
     !> R = PGRND(X, NSUB)：向上取整（浮点返回值）
     function pgrnd(x, nsub) result(r)
       import :: c_int, c_float
       real(c_float), intent(in) :: x
       integer(c_int), intent(out) :: nsub
       real(c_float) :: r
     end function pgrnd
  end interface

  interface
     subroutine pgrnge(x1, x2, xlo, xhi)
       import :: c_float
       real(c_float), intent(in) :: x1, x2
       real(c_float), intent(out) :: xlo, xhi
     end subroutine pgrnge
  end interface

  interface
     subroutine pgqcs(units, xch, ych)
       import :: c_int, c_float
       integer(c_int), intent(in) :: units
       real(c_float), intent(out) :: xch, ych
     end subroutine pgqcs
  end interface

  !---------------------------------------------------------------------
  ! 查询
  !---------------------------------------------------------------------
  public :: pgqinf

  interface
     !> PGQINF(ITEM, VALUE, LENGTH)：VALUE 为定长字符变量（输出），
     !> LENGTH 为实际写入的字符数
     subroutine pgqinf(item, value, length)
       import :: c_int, c_char
       character(kind=c_char, len=*), intent(in) :: item
       character(kind=c_char, len=*), intent(out) :: value
       integer(c_int), intent(out) :: length
     end subroutine pgqinf
  end interface

  !---------------------------------------------------------------------
  ! 交互输入
  !---------------------------------------------------------------------
  public :: pglcur, pgcurs, pgband, pgncur, pgolin, pgcurse, pgncurse

  interface
     subroutine pglcur(maxpt, npt, x, y)
       import :: c_int, c_float
       integer(c_int), intent(in) :: maxpt
       integer(c_int), intent(inout) :: npt
       real(c_float), intent(out) :: x(*), y(*)
     end subroutine pglcur
  end interface

  interface
     !> OK = PGCURS(X, Y, CH)：逻辑结果寄存器返回
     !> （OK 为真表示用户正常终止）
     function pgcurs(x, y, ch) result(ok)
       import :: c_float, c_char
       logical :: ok
       real(c_float), intent(out) :: x, y
       character(kind=c_char, len=1), intent(out) :: ch
     end function pgcurs
  end interface

  interface
     function pgband(mode, posn, xref, yref, x, y, ch) result(ok)
       import :: c_int, c_float, c_char
       logical :: ok
       integer(c_int), intent(in) :: mode, posn
       real(c_float), intent(in) :: xref, yref
       real(c_float), intent(out) :: x, y
       character(kind=c_char, len=1), intent(out) :: ch
     end function pgband
  end interface

  interface
     !> NPTS = PGNCUR(MAXPT, NPT, X, Y, SYMBOL)
     function pgncur(maxpt, npt, x, y, symbol) result(npts)
       import :: c_int, c_float
       integer(c_int) :: npts
       integer(c_int), intent(in) :: maxpt
       integer(c_int), intent(inout) :: npt
       real(c_float), intent(out) :: x(*), y(*)
       integer(c_int), intent(inout) :: symbol
     end function pgncur
  end interface

  interface
     function pgolin(maxpt, npt, x, y, symbol) result(npts)
       import :: c_int, c_float
       integer(c_int) :: npts
       integer(c_int), intent(in) :: maxpt
       integer(c_int), intent(inout) :: npt
       real(c_float), intent(out) :: x(*), y(*)
       integer(c_int), intent(inout) :: symbol
     end function pgolin
  end interface

  interface
     function pgcurse(x, y, ch) result(ier)
       import :: c_int, c_float, c_char
       integer(c_int) :: ier
       real(c_float), intent(out) :: x, y
       character(kind=c_char, len=1), intent(out) :: ch
     end function pgcurse
  end interface

  interface
     function pgncurse(maxpt, npt, x, y, symbol) result(npts)
       import :: c_int, c_float
       integer(c_int) :: npts
       integer(c_int), intent(in) :: maxpt
       integer(c_int), intent(inout) :: npt
       real(c_float), intent(out) :: x(*), y(*)
       integer(c_int), intent(inout) :: symbol
     end function pgncurse
  end interface

  !---------------------------------------------------------------------
  ! 等值线与图像
  !---------------------------------------------------------------------
  public :: pgcons, pgconb, pgconf, pgcont, pgconl, pgvect
  public :: pgimag, pggray, pgpixl, pghi2d, pgwedg

  interface
     subroutine pgcons(a, idim, jdim, i1, i2, j1, j2, c, nc, tr)
       import :: c_int, c_float
       real(c_float), intent(in) :: a(*)
       integer(c_int), intent(in) :: idim, jdim, i1, i2, j1, j2, nc
       real(c_float), intent(in) :: c(*), tr(6)
     end subroutine pgcons
  end interface

  interface
     subroutine pgconb(a, idim, jdim, i1, i2, j1, j2, c, nc, tr, blank)
       import :: c_int, c_float
       real(c_float), intent(in) :: a(*)
       integer(c_int), intent(in) :: idim, jdim, i1, i2, j1, j2, nc
       real(c_float), intent(in) :: c(*), tr(6), blank
     end subroutine pgconb
  end interface

  interface
     subroutine pgconf(a, idim, jdim, i1, i2, j1, j2, c1, c2, tr)
       import :: c_int, c_float
       real(c_float), intent(in) :: a(*)
       integer(c_int), intent(in) :: idim, jdim, i1, i2, j1, j2
       real(c_float), intent(in) :: c1, c2, tr(6)
     end subroutine pgconf
  end interface

  interface
     subroutine pgcont(a, idim, jdim, i1, i2, j1, j2, c, nc, tr)
       import :: c_int, c_float
       real(c_float), intent(in) :: a(*)
       integer(c_int), intent(in) :: idim, jdim, i1, i2, j1, j2, nc
       real(c_float), intent(in) :: c(*), tr(6)
     end subroutine pgcont
  end interface

  interface
     subroutine pgconl(a, idim, jdim, i1, i2, j1, j2, c, tr, label, &
                       intval, minint)
       import :: c_int, c_float, c_char
       real(c_float), intent(in) :: a(*)
       integer(c_int), intent(in) :: idim, jdim, i1, i2, j1, j2
       real(c_float), intent(in) :: c, tr(6)
       character(kind=c_char, len=*), intent(in) :: label
       integer(c_int), intent(in) :: intval, minint
     end subroutine pgconl
  end interface

  interface
     subroutine pgvect(a, b, idim, jdim, i1, i2, j1, j2, c, nc, tr, blank)
       import :: c_int, c_float
       real(c_float), intent(in) :: a(*), b(*)
       integer(c_int), intent(in) :: idim, jdim, i1, i2, j1, j2, nc
       real(c_float), intent(in) :: c(*), tr(6), blank
     end subroutine pgvect
  end interface

  interface
     subroutine pgimag(a, idim, jdim, i1, i2, j1, j2, a1, a2, tr)
       import :: c_int, c_float
       real(c_float), intent(in) :: a(*)
       integer(c_int), intent(in) :: idim, jdim, i1, i2, j1, j2
       real(c_float), intent(in) :: a1, a2, tr(6)
     end subroutine pgimag
  end interface

  interface
     subroutine pggray(a, idim, jdim, i1, i2, j1, j2, fg, bg, tr)
       import :: c_int, c_float
       real(c_float), intent(in) :: a(*)
       integer(c_int), intent(in) :: idim, jdim, i1, i2, j1, j2
       real(c_float), intent(in) :: fg, bg, tr(6)
     end subroutine pggray
  end interface

  interface
     subroutine pgpixl(ia, idim, jdim, i1, i2, j1, j2, x1, x2, y1, y2)
       import :: c_int, c_float
       integer(c_int), intent(in) :: ia(*)
       integer(c_int), intent(in) :: idim, jdim, i1, i2, j1, j2
       real(c_float), intent(in) :: x1, x2, y1, y2
     end subroutine pgpixl
  end interface

  interface
     subroutine pghi2d(data, nxv, nyv, ix1, ix2, iy1, iy2, x, ioff, &
                       bias, center, ylims)
       import :: c_int, c_float
       real(c_float), intent(in) :: data(*)
       integer(c_int), intent(in) :: nxv, nyv, ix1, ix2, iy1, iy2
       real(c_float), intent(in) :: x(*)
       integer(c_int), intent(in) :: ioff
       real(c_float), intent(in) :: bias
       integer(c_int), intent(in) :: center
       real(c_float), intent(inout) :: ylims(2)
     end subroutine pghi2d
  end interface

  interface
     subroutine pgwedg(side, disp, width, fg, bg, label)
       import :: c_float, c_char
       character(kind=c_char, len=*), intent(in) :: side
       real(c_float), intent(in) :: disp, width, fg, bg
       character(kind=c_char, len=*), intent(in) :: label
     end subroutine pgwedg
  end interface

  !---------------------------------------------------------------------
  ! 仅存在于 Fortran 层的回调例程（过程引用实参）
  !---------------------------------------------------------------------
  public :: pgfunx, pgfuny, pgfunt

  ! 用户回调函数的抽象接口：以 C 约定暴露的 REAL FUNCTION F(X)。
  ! 传入的 Fortran 过程必须用 bind(c) 编译,否则跨语言调用地址不可靠
  ! ——这是跨语言回调的固有约束。
  abstract interface
     function pgfun_real(x) bind(c) result(y)
       import :: c_float
       real(c_float), intent(in) :: x
       real(c_float) :: y
     end function pgfun_real
  end interface

  interface
     !> 绘制 Y = FY(X)。FY 需为 bind(c) 编译的 REAL FUNCTION FY(X)。
     subroutine pgfunx(fy, n, xmin, xmax, pgflag)
       import :: c_int, c_float, pgfun_real
       procedure(pgfun_real) :: fy
       integer(c_int), intent(in) :: n, pgflag
       real(c_float), intent(in) :: xmin, xmax
     end subroutine pgfunx
  end interface

  interface
     subroutine pgfuny(fx, n, ymin, ymax, pgflag)
       import :: c_int, c_float, pgfun_real
       procedure(pgfun_real) :: fx
       integer(c_int), intent(in) :: n, pgflag
       real(c_float), intent(in) :: ymin, ymax
     end subroutine pgfuny
  end interface

  interface
     subroutine pgfunt(fx, fy, n, tmin, tmax, pgflag)
       import :: c_int, c_float, pgfun_real
       procedure(pgfun_real) :: fx, fy
       integer(c_int), intent(in) :: n, pgflag
       real(c_float), intent(in) :: tmin, tmax
     end subroutine pgfunt
  end interface

end module pgplot
