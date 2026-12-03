/*
 * cpgplot.h — pgplot-rs 的 C/C++ 接口。
 *
 * 与原版 PGPLOT 5.2 的 libcpgplot（`pgbind` 生成的 `cpgplot.h`）保持
 * 同名同签名：`cpgopen`、`cpgline`、`cpgenv`…；同时导出无 `c` 前缀的
 * Fortran 风格别名（`pgopen`、`pgline`…），二者实现相同。
 *
 * 约定（与原版一致）：
 *   - 输入标量按值（int / float）；数组为 const 指针；
 *   - 输出参数为指针（float* / int*），可传 NULL 忽略；
 *   - 字符串为 NUL 结尾 char*；
 *   - Logical 即 int（非 0 为真）；
 *   - TR（坐标变换）为 float[6]。
 *
 * 链接：-lpgpl_ffi（cdylib 产物名）或直接把 libpgplot.so 指向本库。
 */
#ifndef CPGPLOT_H
#define CPGPLOT_H

#ifdef __cplusplus
extern "C" {
#endif

/* ------------------------------------------------------------------ 设备 */
int  cpgopen(const char *device);
int  cpgbeg(int unit, const char *file, int nxsub, int nysub);
void cpgclos(void);
void cpgend(void);
void cpgslct(int id);
void cpgqid(int *id);
void cpgpage(void);
void cpgeras(void);
void cpgask(int flag);
int  cpgqask(void); /* 扩展：原版 C 接口无查询 */
void cpgbbuf(void);
void cpgebuf(void);
void cpgupdt(void);
void cpgldev(void);

/* ------------------------------------------------------- 视口 / 窗口 / 面板 */
void cpgenv(float xmin, float xmax, float ymin, float ymax, int just, int axis);
void cpgsvp(float xleft, float xright, float ybot, float ytop);
void cpgvsiz(float xleft, float xright, float ybot, float ytop);
void cpgvstd(void);
void cpgswin(float x1, float x2, float y1, float y2);
void cpgqwin(float *x1, float *x2, float *y1, float *y2);
void cpgwnad(float x1, float x2, float y1, float y2);
void cpgsubp(int nxsub, int nysub);
void cpgpani(int nxc, int nyc);
void cpgpanl(int ix, int iy);
void cpgqpan(int *nxc, int *nyc, int *nx, int *ny);
void cpgpap(float width, float aspect);
void cpgqpap(float *width, float *aspect);
void cpgqvp(int units, float *x1, float *x2, float *y1, float *y2);
void cpgqvsz(int units, float *x1, float *x2, float *y1, float *y2);
void cpgscrl(float dx, float dy);
void cpgetxt(void);

/* ------------------------------------------------------------------ 标签 */
void cpglab(const char *xlbl, const char *ylbl, const char *toplbl);
void cpgmtxt(const char *side, float disp, float coord, float fjust,
             const char *text);
void cpgptxt(float x, float y, float angle, float fjust, const char *text);
void cpgqtxt(float x, float y, float angle, float fjust, const char *text,
             float *xbox, float *ybox);
void cpgnote(float x, float y, const char *text); /* Fortran 移植别名 */
void cpgvasp(float xleft, float xright, float ybot, float ytop);
void cpgqsubp(int *nx, int *ny);

/* ------------------------------------------------------------------ 画图 */
void cpgtext(float x, float y, const char *text);
void cpgmove(float x, float y);
void cpgdraw(float x, float y);
void cpgline(int n, const float *xpts, const float *ypts);
void cpgpt(int n, const float *xpts, const float *ypts, int symbol);
void cpgpt1(float xpt, float ypt, int symbol);
void cpgpnts(int n, const float *x, const float *y, const int *symbol, int ns);
void cpgpoly(int n, const float *xpts, const float *ypts);
void cpgarro(float x1, float y1, float x2, float y2);
void cpgcirc(float xcent, float ycent, float radius);
void cpgrect(float x1, float x2, float y1, float y2);
void cpgerr1(int dir, float x, float y, float e, float t);
void cpgerrb(int dir, int n, const float *x, const float *y,
             const float *e, float t);
void cpgerrx(int n, const float *x1, const float *x2, const float *y,
             float t);
void cpgerry(int n, const float *x, const float *y1, const float *y2,
             float t);
void cpgbin(int nbin, const float *x, const float *data, int center);
void cpghist(int n, const float *data, float datmin, float datmax,
             int nbin, int pgflag);
void cpgiden(void);
void cpgsave(void);
void cpgunsa(void);
void cpgbox(const char *xopt, float xtick, int nxsub, const char *yopt,
            float ytick, int nysub);
void cpgtbox(const char *xopt, float xtick, int nxsub, const char *yopt,
             float ytick, int nysub);
void cpgaxis(const char *opt, float x1, float y1, float x2, float y2,
             float v1, float v2, float step, int nsub, float dmajl,
             float dmajr, float fmin, float disp, float orient);
void cpgtick(float x1, float y1, float x2, float y2, float v, float tikl,
             float tikr, float disp, float orient, const char *str);
void cpglen(int units, const char *string, float *xl, float *yl);
void cpgqpos(float *x, float *y);

/* ------------------------------------------------------- 工具（纯计算） */
void  cpgnumb(int mm, int pp, int form, char *string, int *string_length);
float cpgrnd(float x, int *nsub);
void  cpgrnge(float x1, float x2, float *xlo, float *xhi);

/* ------------------------------------------------------------ 属性 / 颜色 */
void cpgsci(int ci);
void cpgqci(int *ci);
void cpgslw(int lw);
void cpgqlw(int *lw);
void cpgsls(int ls);
void cpgqls(int *ls);
void cpgsch(float size);
void cpgqch(float *size);
void cpgscf(int font);
void cpgqcf(int *font);
void cpgsfs(int fs);
void cpgqfs(int *fs);
void cpgshs(float angle, float sepn, float phase);
void cpgqhs(float *angle, float *sepn, float *phase);
void cpgsah(int fs, float angle, float barb);
void cpgqah(int *fs, float *angle, float *barb);
void cpgscir(int icilo, int icihi);
void cpgqcir(int *icilo, int *icihi);
void cpgstbg(int tbci);
void cpgqtbg(int *tbci);
void cpgsclp(int state);
void cpgqclp(int *state);
void cpgscr(int ci, float cr, float cg, float cb);
void cpgqcr(int ci, float *cr, float *cg, float *cb);
void cpgqcol(int *ci1, int *ci2);
void cpgshls(int ci, float ch, float cl, float cs);
void cpgscrn(int ci, const char *name, int *ier);
void cpgsitf(int itf);
void cpgqitf(int *itf);
void cpgctab(const float *l, const float *r, const float *g, const float *b,
             int nc, float contra, float bright);

/* ------------------------------------------------------------------ 查询 */
void cpgqinf(const char *item, char *value, int *value_length);
void cpgqdt(int n, char *type, int *type_length, char *descr,
            int *descr_length, int *inter);
void cpgqndt(int *n);
void cpgqcs(int units, float *xch, float *ych);
void cpgapp(const char *name); /* 原版 5.3 扩展 */

/* -------------------------------------------------------------- 交互例程 */
int  cpgcurs(float *x, float *y, char *ch_scalar);
int  cpgband(int mode, int posn, float xref, float yref, float *x, float *y,
             char *ch_scalar);
void cpglcur(int maxpt, int *npt, float *x, float *y);
int  cpgncur(int maxpt, int *npt, float *x, float *y, int symbol);
int  cpgolin(int maxpt, int *npt, float *x, float *y, int symbol);

/* --------------------------------------------------------- 图像 / 等值线 */
void cpgcons(const float *a, int idim, int jdim, int i1, int i2, int j1,
             int j2, const float *c, int nc, const float *tr);
void cpgconb(const float *a, int idim, int jdim, int i1, int i2, int j1,
             int j2, const float *c, int nc, const float *tr, float blank);
void cpgconf(const float *a, int idim, int jdim, int i1, int i2, int j1,
             int j2, float c1, float c2, const float *tr);
void cpgconl(const float *a, int idim, int jdim, int i1, int i2, int j1,
             int j2, float c, const float *tr, const char *label,
             int intval, int minint);
void cpgcont(const float *a, int idim, int jdim, int i1, int i2, int j1,
             int j2, const float *c, int nc, const float *tr);
void cpgvect(const float *a, const float *b, int idim, int jdim, int i1,
             int i2, int j1, int j2, float c, int nc, const float *tr,
             float blank);
void cpgimag(const float *a, int idim, int jdim, int i1, int i2, int j1,
             int j2, float a1, float a2, const float *tr);
void cpggray(const float *a, int idim, int jdim, int i1, int i2, int j1,
             int j2, float fg, float bg, const float *tr);
void cpgpixl(const int *ia, int idim, int jdim, int i1, int i2, int j1,
             int j2, float x1, float x2, float y1, float y2);
void cpgwedg(const char *side, float disp, float width, float fg, float bg,
             const char *label);
void cpghi2d(const float *data, int nxv, int nyv, int ix1, int ix2, int iy1,
             int iy2, const float *x, int ioff, float bias, int center,
             float *ylims);

/* ======================================================================
 * Fortran 风格别名（无 `c` 前缀）：实现与上表完全相同。
 * 原版 libcpgplot 仅导出 `cpgX`；为兼容直接以 `pgX` 书写的移植代码，
 * 本库同时导出下列符号。
 * ====================================================================== */
#define PGPLOT_PG_ALIASES 1

int  pgopen(const char *device);
int  pgbeg(int unit, const char *file, int nxsub, int nysub);
void pgclos(void);
void pgend(void);
void pgslct(int id);
void pgqid(int *id);
void pgpage(void);
void pgeras(void);
void pgask(int flag);
int  pgqask(void);
void pgbbuf(void);
void pgebuf(void);
void pgupdt(void);
void pgldev(void);

void pgenv(float xmin, float xmax, float ymin, float ymax, int just, int axis);
void pgsvp(float xleft, float xright, float ybot, float ytop);
void pgvsiz(float xleft, float xright, float ybot, float ytop);
void pgvstd(void);
void pgswin(float x1, float x2, float y1, float y2);
void pgqwin(float *x1, float *x2, float *y1, float *y2);
void pgwnad(float x1, float x2, float y1, float y2);
void pgsubp(int nxsub, int nysub);
void pgpani(int nxc, int nyc);
void pgpanl(int ix, int iy);
void pgqpan(int *nxc, int *nyc, int *nx, int *ny);
void pgpap(float width, float aspect);
void pgqpap(float *width, float *aspect);
void pgqvp(int units, float *x1, float *x2, float *y1, float *y2);
void pgqvsz(int units, float *x1, float *x2, float *y1, float *y2);
void pgscrl(float dx, float dy);
void pgetxt(void);

void pglab(const char *xlbl, const char *ylbl, const char *toplbl);
void pgmtxt(const char *side, float disp, float coord, float fjust,
            const char *text);
void pgptxt(float x, float y, float angle, float fjust, const char *text);
void pgqtxt(float x, float y, float angle, float fjust, const char *text,
            float *xbox, float *ybox);
void pgnote(float x, float y, const char *text);
void pgvasp(float xleft, float xright, float ybot, float ytop);
void pgqsubp(int *nx, int *ny);

void pgtext(float x, float y, const char *text);
void pgmove(float x, float y);
void pgdraw(float x, float y);
void pgline(int n, const float *xpts, const float *ypts);
void pgpt(int n, const float *xpts, const float *ypts, int symbol);
void pgpt1(float xpt, float ypt, int symbol);
void pgpnts(int n, const float *x, const float *y, const int *symbol, int ns);
void pgpoly(int n, const float *xpts, const float *ypts);
void pgarro(float x1, float y1, float x2, float y2);
void pgcirc(float xcent, float ycent, float radius);
void pgrect(float x1, float x2, float y1, float y2);
void pgerr1(int dir, float x, float y, float e, float t);
void pgerrb(int dir, int n, const float *x, const float *y,
            const float *e, float t);
void pgerrx(int n, const float *x1, const float *x2, const float *y, float t);
void pgerry(int n, const float *x, const float *y1, const float *y2, float t);
void pgbin(int nbin, const float *x, const float *data, int center);
void pghist(int n, const float *data, float datmin, float datmax, int nbin,
            int pgflag);
void pgiden(void);
void pgsave(void);
void pgunsa(void);
void pgbox(const char *xopt, float xtick, int nxsub, const char *yopt,
           float ytick, int nysub);
void pgtbox(const char *xopt, float xtick, int nxsub, const char *yopt,
            float ytick, int nysub);
void pgaxis(const char *opt, float x1, float y1, float x2, float y2, float v1,
            float v2, float step, int nsub, float dmajl, float dmajr,
            float fmin, float disp, float orient);
void pgtick(float x1, float y1, float x2, float y2, float v, float tikl,
            float tikr, float disp, float orient, const char *str);
void pglen(int units, const char *string, float *xl, float *yl);
void pgqpos(float *x, float *y);

void  pgnumb(int mm, int pp, int form, char *string, int *string_length);
float pgrnd(float x, int *nsub);
void  pgrnge(float x1, float x2, float *xlo, float *xhi);

void pgsci(int ci);
void pgqci(int *ci);
void pgslw(int lw);
void pgqlw(int *lw);
void pgsls(int ls);
void pgqls(int *ls);
void pgsch(float size);
void pgqch(float *size);
void pgscf(int font);
void pgqcf(int *font);
void pgsfs(int fs);
void pgqfs(int *fs);
void pgshs(float angle, float sepn, float phase);
void pgqhs(float *angle, float *sepn, float *phase);
void pgsah(int fs, float angle, float barb);
void pgqah(int *fs, float *angle, float *barb);
void pgscir(int icilo, int icihi);
void pgqcir(int *icilo, int *icihi);
void pgstbg(int tbci);
void pgqtbg(int *tbci);
void pgsclp(int state);
void pgqclp(int *state);
void pgscr(int ci, float cr, float cg, float cb);
void pgqcr(int ci, float *cr, float *cg, float *cb);
void pgqcol(int *ci1, int *ci2);
void pgshls(int ci, float ch, float cl, float cs);
void pgscrn(int ci, const char *name, int *ier);
void pgsitf(int itf);
void pgqitf(int *itf);
void pgctab(const float *l, const float *r, const float *g, const float *b,
            int nc, float contra, float bright);

void pgqinf(const char *item, char *value, int *value_length);
void pgqdt(int n, char *type, int *type_length, char *descr, int *descr_length,
           int *inter);
void pgqndt(int *n);
void pgqcs(int units, float *xch, float *ych);
void pgapp(const char *name);

int  pgcurs(float *x, float *y, char *ch_scalar);
int  pgband(int mode, int posn, float xref, float yref, float *x, float *y,
            char *ch_scalar);
void pglcur(int maxpt, int *npt, float *x, float *y);
int  pgncur(int maxpt, int *npt, float *x, float *y, int symbol);
int  pgolin(int maxpt, int *npt, float *x, float *y, int symbol);

void pgcons(const float *a, int idim, int jdim, int i1, int i2, int j1, int j2,
            const float *c, int nc, const float *tr);
void pgconb(const float *a, int idim, int jdim, int i1, int i2, int j1, int j2,
            const float *c, int nc, const float *tr, float blank);
void pgconf(const float *a, int idim, int jdim, int i1, int i2, int j1, int j2,
            float c1, float c2, const float *tr);
void pgconl(const float *a, int idim, int jdim, int i1, int i2, int j1, int j2,
            float c, const float *tr, const char *label, int intval,
            int minint);
void pgcont(const float *a, int idim, int jdim, int i1, int i2, int j1, int j2,
            const float *c, int nc, const float *tr);
void pgvect(const float *a, const float *b, int idim, int jdim, int i1, int i2,
            int j1, int j2, float c, int nc, const float *tr, float blank);
void pgimag(const float *a, int idim, int jdim, int i1, int i2, int j1, int j2,
            float a1, float a2, const float *tr);
void pggray(const float *a, int idim, int jdim, int i1, int i2, int j1, int j2,
            float fg, float bg, const float *tr);
void pgpixl(const int *ia, int idim, int jdim, int i1, int i2, int j1, int j2,
            float x1, float x2, float y1, float y2);
void pgwedg(const char *side, float disp, float width, float fg, float bg,
            const char *label);
void pghi2d(const float *data, int nxv, int nyv, int ix1, int ix2, int iy1,
            int iy2, const float *x, int ioff, float bias, int center,
            float *ylims);

#ifdef __cplusplus
}
#endif

#endif /* CPGPLOT_H */
