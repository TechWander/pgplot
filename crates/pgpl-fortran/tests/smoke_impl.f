C     smoke_impl.f —— 传统 F77 隐式接口冒烟测试（不使用 use pgplot）。
C     直接依赖 gfortran 默认的 <name>_ 符号改名 + 全引用传参 + 字符隐藏长度
C     约定,链接 libpgpl_fortran.so/.a 即可。覆盖 PGOPEN/PGENV/PGLINE/PGPTXT/PGCLOS。
C     固定格式：代码限于第 7-72 列,续行符置于第 6 列。
      PROGRAM SMOKEIMPL
      EXTERNAL PGENV, PGLINE, PGPTXT, PGCLOS
      INTEGER PGOPEN
      INTEGER IER, N
      REAL X(101), Y(101)
      CHARACTER*80 DEV
      DO 10 I = 1, 101
        T = REAL(I-1) * 6.2831853 / 100.0
        X(I) = T
        Y(I) = COS(T)
   10 CONTINUE
      N = 101
      DEV = '/tmp/pgpl_fortran_impl.png/PNG'
      IER = PGOPEN(DEV)
      IF (IER .LE. 0) THEN
        WRITE(*,*) 'PGOPEN FAILED IER=', IER
        STOP 1
      END IF
      CALL PGENV(0.0, 6.28, -1.2, 1.2, 0, 0)
      CALL PGLINE(N, X, Y)
      CALL PGPTXT(3.14, 0.9, 0.0, 0.5,
     .           'cos(x) via pgplot.rs (implicit)')
      CALL PGCLOS
      WRITE(*,*) 'smoke_impl OK'
      END
