/*
 * c_abi.c —— pgplot-rs 的 C/C++ FFI 向后兼容冒烟测试。
 *
 * 用 gcc/cc 编译并链接 libpgpl_ffi.so，直接 #include "cpgplot.h"，
 * 调用与原版 PGPLOT 同名同签名的 cpg* 例程，绘制一条正弦曲线并落地
 * PNG。成功打印 "c_abi OK"，任一断言失败以非零码退出。
 *
 * 构建/运行见同目录 c_abi.rs（cargo 集成测试会自动调用）。
 */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "cpgplot.h"

#define N 200

int main(void)
{
    float x[N], y[N];
    int i, id;
    const char *path = "/tmp/pgpl_c_abi.png";
    char spec[256];

    for (i = 0; i < N; i++) {
        x[i] = (float)i * 6.2831853f / (float)(N - 1);
        y[i] = sinf(x[i]);
    }

    snprintf(spec, sizeof(spec), "%s/PNG", path);
    id = cpgopen(spec);
    if (id <= 0) {
        fprintf(stderr, "cpgopen 失败: %d\n", id);
        return 1;
    }

    cpgenv(0.0f, 6.2831853f, -1.2f, 1.2f, 0, 0);
    cpgsci(2);              /* 绿色曲线 */
    cpgslw(2);             /* 线宽 2 */
    cpgline(N, x, y);
    cpgsci(3);             /* 红色标记 */
    cpgpt(20, x, y, 1);    /* 每隔 ~9 点画方框 */
    cpgsci(1);             /* 白/黑前景 */
    cpgptxt(3.14f, 0.9f, 0.0f, 0.5f, "sin(x) via pgplot.rs (C ABI)");
    cpglab("X (rad)", "Y", "C FFI Smoke Test");
    cpgbox("bct", 0.0f, 0, "bcnst", 0.0f, 0);

    cpgclos();

    /* 校验产物：存在且为合法 PNG 头 */
    FILE *f = fopen(path, "rb");
    if (!f) {
        fprintf(stderr, "PNG 未生成: %s\n", path);
        return 2;
    }
    unsigned char sig[8];
    if (fread(sig, 1, 8, f) != 8 ||
        memcmp(sig, "\x89PNG\r\n\x1a\n", 8) != 0) {
        fprintf(stderr, "非法 PNG 签名\n");
        fclose(f);
        return 3;
    }
    fclose(f);

    printf("c_abi OK\n");
    return 0;
}
