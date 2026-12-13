// FNAC 3 recompilation — Nintendo Switch frontend.
//
// This milestone loads the frame that fnac-decompile composed on the PC
// (`preview.bin`) and shows it with libnx. The deko3d renderer replaces this
// blit in the next milestone; the data path is the same.
//
// SD card layout (any one of these works):
//   sdmc:/switch/fnac3/recomp/preview.bin
//   sdmc:/switch/fnac3recomp/preview.bin
//   sdmc:/switch/preview.bin
//   sdmc:/switch/fnac3recomp.nro + sdmc:/switch/preview.bin

#include <dirent.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <switch.h>

#define FB_WIDTH  1280
#define FB_HEIGHT 720

#define PREVIEW_MAGIC "FNAP"
#define BUILD_TAG "diag build 4"

static const char* const FALLBACK_PATHS[] = {
    "sdmc:/switch/fnac3/preview.bin",
    "sdmc:/switch/fnac3recomp/preview.bin",
    "sdmc:/switch/preview.bin",
    "sdmc:/fnac3/preview.bin",
    "sdmc:/preview.bin",
};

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

// Print the entries of a folder so the user can see what the card holds.
static void list_dir(const char* path) {
    DIR* dir = opendir(path);
    if (!dir) {
        printf("  %s: cannot open (errno %d)\n", path, errno);
        return;
    }
    printf("  %s:\n", path);
    struct dirent* ent;
    int count = 0;
    while ((ent = readdir(dir)) != NULL && count < 24) {
        if (strcmp(ent->d_name, ".") == 0 || strcmp(ent->d_name, "..") == 0) continue;
        printf("    %s\n", ent->d_name);
        count++;
    }
    if (count == 24) printf("    ...\n");
    if (count == 0) printf("    (empty)\n");
    closedir(dir);
}

static void wait_for_plus(void) {
    PadState pad;
    padConfigureInput(1, HidNpadStyleSet_NpadStandard);
    padInitializeDefault(&pad);
    while (appletMainLoop()) {
        padUpdate(&pad);
        if (padGetButtonsDown(&pad) & HidNpadButton_Plus) break;
        consoleUpdate(NULL);
    }
}

static void show_message_and_wait(const char* line1, const char* line2, const char* line3) {
    consoleInit(NULL);
    printf("FNAC 3 recomp - %s\n\n", BUILD_TAG);
    if (line1) printf("%s\n", line1);
    if (line2) printf("%s\n", line2);
    if (line3) printf("%s\n", line3);
    printf("\nPress + to exit.\n");
    consoleUpdate(NULL);
    wait_for_plus();
    consoleExit(NULL);
}

int main(int argc, char* argv[]) {
    Result rc_fs = fsInitialize();
    Result rc_sd = fsdevMountSdmc();

    size_t file_size = 0;
    u8* file = NULL;
    char used_path[512];
    used_path[0] = 0;

    // The folder of the .nro comes first: put preview.bin next to it.
    char nro_dir_path[512];
    nro_dir_path[0] = 0;
    if (argc > 0 && argv[0] && strncmp(argv[0], "sdmc:/", 6) == 0) {
        strncpy(nro_dir_path, argv[0], sizeof(nro_dir_path) - 12);
        nro_dir_path[sizeof(nro_dir_path) - 12] = 0;
        char* slash = strrchr(nro_dir_path, '/');
        if (slash) {
            slash[1] = 0;
            strncat(nro_dir_path, "preview.bin",
                    sizeof(nro_dir_path) - strlen(nro_dir_path) - 1);
            file = load_file(nro_dir_path, &file_size);
            if (file) snprintf(used_path, sizeof(used_path), "%s", nro_dir_path);
        }
    }

    for (size_t i = 0; !file && i < sizeof(FALLBACK_PATHS) / sizeof(FALLBACK_PATHS[0]); i++) {
        file = load_file(FALLBACK_PATHS[i], &file_size);
        if (file) snprintf(used_path, sizeof(used_path), "%s", FALLBACK_PATHS[i]);
    }

    if (!file) {
        consoleInit(NULL);
        printf("FNAC 3 recomp - %s\n\n", BUILD_TAG);
        printf("Cannot open preview.bin\n");
        printf("fsInitialize: 0x%08x\n", rc_fs);
        printf("SD mount:     0x%08x\n\n", rc_sd);
        printf("argv[0]: %s\n", (argc > 0 && argv[0]) ? argv[0] : "(none)");
        list_dir("sdmc:/");
        list_dir("sdmc:/switch");
        list_dir(nro_dir_path[0] ? nro_dir_path : "sdmc:/switch");
        printf("\nPut preview.bin next to the .nro.\n");
        printf("Press + to exit.\n");
        consoleUpdate(NULL);
        wait_for_plus();
        consoleExit(NULL);
        return 0;
    }

    if (file_size < 16 || memcmp(file, PREVIEW_MAGIC, 4) != 0) {
        free(file);
        show_message_and_wait("preview.bin is not a frame file.",
                              "Run scripts/decompile.sh with --preview N",
                              "and copy work/preview.bin again.");
        return 1;
    }

    u32 width = (u32)file[8] | ((u32)file[9] << 8) | ((u32)file[10] << 16) | ((u32)file[11] << 24);
    u32 height = (u32)file[12] | ((u32)file[13] << 8) | ((u32)file[14] << 16) | ((u32)file[15] << 24);
    const u8* pixels = file + 16;
    if (width == 0 || height == 0 || file_size < 16 + (size_t)width * height * 4) {
        free(file);
        show_message_and_wait("preview.bin is cut short.", NULL, NULL);
        return 1;
    }

    // Short status screen: it proves which file was loaded and its size.
    consoleInit(NULL);
    printf("FNAC 3 recomp - %s\n\n", BUILD_TAG);
    printf("Loaded preview.bin\n");
    printf("path:   %s\n", used_path);
    printf("size:   %u bytes\n", (unsigned)file_size);
    printf("image:  %ux%u\n\n", (unsigned)width, (unsigned)height);
    printf("The frame follows in 3 seconds.\n");
    printf("Press + to exit.\n");
    consoleUpdate(NULL);
    svcSleepThread(3000000000L);
    consoleExit(NULL);

    NWindow* win = nwindowGetDefault();
    Framebuffer fb;
    Result rc_fb = framebufferCreate(&fb, win, FB_WIDTH, FB_HEIGHT, PIXEL_FORMAT_RGBA_8888, 2);
    if (R_FAILED(rc_fb)) {
        free(file);
        show_message_and_wait("Cannot make the screen buffer.", NULL, NULL);
        return 1;
    }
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
        if (down & HidNpadButton_Plus) break;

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
