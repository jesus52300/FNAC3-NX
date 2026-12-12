// FNAC 3 recompilation — Nintendo Switch frontend.
//
// This milestone loads the frame that fnac-decompile composed on the PC
// (`preview.bin`) and shows it with libnx. The deko3d renderer replaces this
// blit in the next milestone; the data path is the same.
//
// SD card layout:
//   sdmc:/switch/fnac3/preview.bin

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <switch.h>

#define FB_WIDTH  1280
#define FB_HEIGHT 720

#define PREVIEW_PATH "sdmc:/switch/fnac3/preview.bin"
#define PREVIEW_MAGIC "FNAP"

static u8* load_file(const char* path, size_t* out_size) {
    FILE* f = fopen(path, "rb");
    if (!f) return NULL;
    if (fseek(f, 0, SEEK_END) != 0) { fclose(f); return NULL; }
    long size = ftell(f);
    if (size <= 0) { fclose(f); return NULL; }
    rewind(f);
    u8* data = (u8*)malloc((size_t)size);
    if (!data) { fclose(f); return NULL; }
    if (fread(data, 1, (size_t)size, f) != (size_t)size) {
        free(data);
        fclose(f);
        return NULL;
    }
    fclose(f);
    *out_size = (size_t)size;
    return data;
}

int main(int argc, char* argv[]) {
    (void)argc;
    (void)argv;

    fsInitialize();
    fsdevMountSdmc();

    size_t file_size = 0;
    u8* file = load_file(PREVIEW_PATH, &file_size);
    if (!file) {
        // Keep the screen alive so the user can read the hbmenu log.
        consoleInit(NULL);
        printf("FNAC 3 recomp\n\n");
        printf("Cannot open %s\n\n", PREVIEW_PATH);
        printf("Run fnac-decompile with --preview N on the PC,\n");
        printf("then copy work/preview.bin to that path.\n\n");
        printf("Press + to exit.\n");
        consoleUpdate(NULL);
        PadState pad;
        padConfigureInput(1, HidNpadStyleSet_NpadStandard);
        padInitializeDefault(&pad);
        while (appletMainLoop()) {
            padUpdate(&pad);
            if (padGetButtonsDown(&pad) & HidNpadButton_Plus) break;
            consoleUpdate(NULL);
        }
        consoleExit(NULL);
        return 0;
    }

    if (file_size < 16 || memcmp(file, PREVIEW_MAGIC, 4) != 0) {
        free(file);
        return 1;
    }

    u32 width = (u32)file[8] | ((u32)file[9] << 8) | ((u32)file[10] << 16) | ((u32)file[11] << 24);
    u32 height = (u32)file[12] | ((u32)file[13] << 8) | ((u32)file[14] << 16) | ((u32)file[15] << 24);
    const u8* pixels = file + 16;
    if (width == 0 || height == 0 || file_size < 16 + (size_t)width * height * 4) {
        free(file);
        return 1;
    }

    NWindow* win = nwindowGetDefault();
    Framebuffer fb;
    framebufferCreate(&fb, win, FB_WIDTH, FB_HEIGHT, PIXEL_FORMAT_RGBA_8888, 2);
    framebufferMakeLinear(&fb);

    padConfigureInput(1, HidNpadStyleSet_NpadStandard);
    PadState pad;
    padInitializeDefault(&pad);

    // Fit the frame inside the screen, keeping its 4:3 shape.
    float scale_x = (float)FB_WIDTH / (float)width;
    float scale_y = (float)FB_HEIGHT / (float)height;
    float scale = scale_x < scale_y ? scale_x : scale_y;
    u32 draw_w = (u32)((float)width * scale);
    u32 draw_h = (u32)((float)height * scale);
    u32 offset_x = (FB_WIDTH - draw_w) / 2;
    u32 offset_y = (FB_HEIGHT - draw_h) / 2;

    while (appletMainLoop()) {
        padUpdate(&pad);
        u64 down = padGetButtonsDown(&pad);
        if (down & (HidNpadButton_Plus | HidNpadButton_B)) break;

        u32 stride = 0;
        u32* fb_ptr = (u32*)framebufferBegin(&fb, &stride);
        u32 stride_px = stride / sizeof(u32);

        for (u32 y = 0; y < FB_HEIGHT; y++) {
            for (u32 x = 0; x < FB_WIDTH; x++) {
                u32 color = 0xFF000000u;
                if (x >= offset_x && x < offset_x + draw_w && y >= offset_y && y < offset_y + draw_h) {
                    u32 sx = (x - offset_x) * width / draw_w;
                    u32 sy = (y - offset_y) * height / draw_h;
                    const u8* p = pixels + ((size_t)sy * width + sx) * 4;
                    color = RGBA8_MAXALPHA(p[0], p[1], p[2]);
                }
                fb_ptr[y * stride_px + x] = color;
            }
        }

        framebufferEnd(&fb);
    }

    framebufferClose(&fb);
    free(file);
    fsdevUnmountAll();
    fsExit();
    return 0;
}
