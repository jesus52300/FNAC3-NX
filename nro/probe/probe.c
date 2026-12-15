// FNAC 3 recomp — environment probe, part 2.
//
// Part 1 said: applet type 0 (Application), sdmc works, game.fnac reads, and
// the process reports 3189 MB total with 3185 MB used (about 4 MB free).
// This probe asks the question that matters: can we allocate memory, and can
// deko3d start? It uses no game code.
//
// Build: scripts/build-probe.sh. Copy probe.nro to sdmc:/switch/fnac3/.

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <deko3d.h>
#include <switch.h>

static FILE* g_log;

static void line(const char* text) {
    printf("%s\n", text);
    consoleUpdate(NULL);
    if (g_log) {
        fprintf(g_log, "%s\n", text);
        fflush(g_log);
    }
}

static void linef(const char* fmt, ...) {
    char buf[256];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(buf, sizeof(buf), fmt, ap);
    va_end(ap);
    line(buf);
}

int main(int argc, char** argv) {
    (void)argc;
    (void)argv;
    consoleInit(NULL);

    fsInitialize();
    fsdevMountSdmc();
    g_log = fopen("sdmc:/switch/fnac3/probe.log", "w");
    if (!g_log) g_log = fopen("sdmc:/probe.log", "w");

    line("FNAC probe 2");

    // 1. Plain heap: how much can malloc give?
    static const size_t sizes[] = {1u << 20,  4u << 20,  8u << 20,  16u << 20,
                                   32u << 20, 64u << 20, 128u << 20, 256u << 20};
    for (unsigned i = 0; i < sizeof(sizes) / sizeof(sizes[0]); i++) {
        void* p = malloc(sizes[i]);
        if (p) {
            memset(p, 0, sizes[i]);
            free(p);
            linef("malloc %3u MB ok", (unsigned)(sizes[i] >> 20));
        } else {
            linef("malloc %3u MB FAIL", (unsigned)(sizes[i] >> 20));
        }
    }

    // 2. deko3d device.
    DkDeviceMaker dm;
    dkDeviceMakerDefaults(&dm);
    DkDevice dev = dkDeviceCreate(&dm);
    linef("dkDeviceCreate %d", dev ? 1 : 0);
    if (!dev) {
        line("stop: no device");
        goto wait;
    }

    // 3. A plain GPU block, 8 MB.
    {
        DkMemBlockMaker m;
        dkMemBlockMakerDefaults(&m, dev, 8u << 20);
        m.flags = DkMemBlockFlags_CpuUncached | DkMemBlockFlags_GpuCached;
        DkMemBlock b = dkMemBlockCreate(&m);
        linef("memblock 8 MB %d", b ? 1 : 0);
        if (b) dkMemBlockDestroy(b);
    }

    // 4. A 1024x768 render target block, like the frame buffers.
    {
        DkImageLayoutMaker lm;
        dkImageLayoutMakerDefaults(&lm, dev);
        lm.flags = DkImageFlags_UsageRender | DkImageFlags_UsagePresent | DkImageFlags_HwCompression;
        lm.format = DkImageFormat_RGBA8_Unorm;
        lm.dimensions[0] = 1024;
        lm.dimensions[1] = 768;
        DkImageLayout layout;
        dkImageLayoutInitialize(&layout, &lm);
        uint32_t size = dkImageLayoutGetSize(&layout);
        uint32_t align = dkImageLayoutGetAlignment(&layout);
        uint32_t padded = (size + align - 1) & ~(align - 1);
        linef("fb image %u KB", (unsigned)(padded >> 10));
        DkMemBlockMaker m;
        dkMemBlockMakerDefaults(&m, dev, padded * 3);
        m.flags = DkMemBlockFlags_GpuCached | DkMemBlockFlags_Image;
        DkMemBlock b = dkMemBlockCreate(&m);
        linef("memblock 3x fb %d", b ? 1 : 0);
        if (b) dkMemBlockDestroy(b);
    }

    // 5. Queue.
    {
        DkQueueMaker qm;
        dkQueueMakerDefaults(&qm, dev);
        qm.flags = DkQueueFlags_Graphics;
        DkQueue q = dkQueueCreate(&qm);
        linef("dkQueueCreate %d", q ? 1 : 0);
        if (q) dkQueueDestroy(q);
    }

    dkDeviceDestroy(dev);
    line("deko3d tests done");

wait:
    line("Press + to exit.");
    PadState pad;
    padConfigureInput(1, HidNpadStyleSet_NpadStandard);
    padInitializeDefault(&pad);
    while (appletMainLoop()) {
        padUpdate(&pad);
        if (padGetButtonsDown(&pad) & HidNpadButton_Plus) break;
        consoleUpdate(NULL);
        svcSleepThread(16666666ULL);
    }
    if (g_log) fclose(g_log);
    consoleExit(NULL);
    return 0;
}
