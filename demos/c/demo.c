/*
 * demo.c —— pgplot-rs 的 C/C++ demo（与 crates/pgpl/examples/demo.rs 等价）。
 *
 * 直接 #include "cpgplot.h"，调用与原版 PGPLOT 同名同签名的 cpg* 例程，
 * 绘制 2×2 面板图：正弦/余弦折线 + 散点 + 转义文本/轴标签、等值线、
 * 灰度图像、伪随机散点簇，落地 PNG。
 *
 * 构建/运行见同目录 build.sh。
 */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "cpgplot.h"

#define NG 40 /* 网格维度 */

/* 平滑测试场（列主序，与 Fortran 内存布局一致）：a[i + j*NG]，i,j∈[0,NG)。 */
static void field(float *a)
{
    for (int j = 0; j < NG; j++) {
        for (int i = 0; i < NG; i++) {
            float x = (float)i / (NG - 1);
            float y = (float)j / (NG - 1);
            a[i + j * NG] = sinf(6.0f * M_PI * x) * cosf(4.0f * M_PI * y);
        }
    }
}

int main(void)
{
    const char *path = "/tmp/pgpl_c_demo.png";
    char spec[256];
    snprintf(spec, sizeof(spec), "%s/PNG", path);

    int id = cpgopen(spec);
    if (id <= 0) {
        fprintf(stderr, "cpgopen 失败: %d\n", id);
        return 1;
    }

    /* 变换矩阵：把 [1,NG] 索引映射到世界坐标 [0,1]。 */
    float s = 1.0f / (NG - 1);
    float tr[6] = {-s, s, 0.0f, -s, 0.0f, s};
    float a[NG * NG];
    field(a);

    cpgsubp(2, 2); /* 之后 4 次 cpgenv 自动填满 TL,TR,BL,BR */

    /* ---- 面板 TL：正弦 / 余弦 + 稀疏散点 + 轴标签 ---- */
    {
        enum { M = 240 };
        float x[M + 1], ys[M + 1], yc[M + 1];
        for (int i = 0; i <= M; i++) {
            x[i] = (float)i * 6.2831853f / M;
            ys[i] = sinf(x[i]);
            yc[i] = cosf(x[i]);
        }
        cpgenv(0.0f, 6.2831853f, -1.2f, 1.2f, 0, 0);
        cpgslw(2);
        cpgsci(2);
        cpgline(M + 1, x, ys);
        cpgslw(1);
        cpgsci(3);
        cpgline(M + 1, x, yc);
        float mx[13], my[13];
        for (int k = 0; k < 13; k++) {
            mx[k] = x[k * 20];
            my[k] = ys[k * 20];
        }
        cpgsci(4);
        cpgpt(13, mx, my, 1);
        cpgsci(1);
        cpglab("\\gq\\gr (rad)", "sin \\gq, cos \\gq", "C \\fIdemo");
        cpgptxt(3.14f, 1.05f, 0.0f, 0.5f, "\\fIpgplot\\fr via C ABI");
    }

    /* ---- 面板 TR：等值线 ---- */
    {
        float lev[9];
        for (int k = 0; k < 9; k++)
            lev[k] = (k - 4) * 0.25f;
        cpgenv(0.0f, 1.0f, 0.0f, 1.0f, 0, 0);
        cpgsci(1);
        cpgcont(a, NG, NG, 1, NG, 1, NG, lev, 9, tr);
        cpgptxt(0.5f, 1.02f, 0.0f, 0.5f, "Contour");
    }

    /* ---- 面板 BL：灰度图像 + 零等值线 ---- */
    {
        float zero[1] = {0.0f};
        cpgenv(0.0f, 1.0f, 0.0f, 1.0f, 0, 0);
        cpggray(a, NG, NG, 1, NG, 1, NG, 1.0f, 0.0f, tr);
        cpgsci(2);
        cpgcont(a, NG, NG, 1, NG, 1, NG, zero, 1, tr);
        cpgsci(1);
    }

    /* ---- 面板 BR：伪随机散点簇 ---- */
    {
        enum { NP = 400 };
        float px[NP], py[NP];
        unsigned seed = 12345u;
        for (int i = 0; i < NP; i++) {
            seed = seed * 1103515245u + 12345u;
            px[i] = ((float)(seed >> 8) / 8388608.0f - 1.0f) * 2.5f;
            seed = seed * 1103515245u + 12345u;
            py[i] = ((float)(seed >> 8) / 8388608.0f - 1.0f) * 2.5f;
        }
        cpgenv(-3.0f, 3.0f, -3.0f, 3.0f, 0, 0);
        cpgsci(6);
        cpgpt(NP, px, py, -1);
        cpgsci(1);
    }

    cpgclos();

    /* 校验产物。 */
    FILE *f = fopen(path, "rb");
    if (!f) {
        fprintf(stderr, "PNG 未生成: %s\n", path);
        return 2;
    }
    unsigned char sig[8];
    int ok = fread(sig, 1, 8, f) == 8 && memcmp(sig, "\x89PNG\r\n\x1a\n", 8) == 0;
    fclose(f);
    if (!ok) {
        fprintf(stderr, "非法 PNG 签名\n");
        return 3;
    }
    printf("C demo OK: %s\n", path);
    return 0;
}
