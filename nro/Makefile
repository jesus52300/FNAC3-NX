#---------------------------------------------------------------------------------
# FNAC 3 port — Nintendo Switch NRO
#
# Single-pass build (no recursive make) so that a project path with spaces
# works on Windows, Linux and macOS. Link the Rust runtime (RUSTLIB, built by
# scripts/build-nro.sh) with the deko3d frontend.
#---------------------------------------------------------------------------------
.SUFFIXES:

ifeq ($(strip $(DEVKITPRO)),)
$(error "Please set DEVKITPRO in your environment. export DEVKITPRO=<path to>/devkitpro")
endif

TOPDIR ?= $(CURDIR)
include $(DEVKITPRO)/libnx/switch_rules

TARGET      := fnac3recomp
BUILD       := build
SOURCES     := source
INCLUDES    := include

APP_TITLE := FNAC3 1216q
APP_AUTHOR  := jesus5230
APP_VERSION := 0.2.0
APP_ICON    := $(CURDIR)/icon.jpg

ARCH    := -march=armv8-a+crc+crypto -mtune=cortex-a57 -mtp=soft -fPIE

LD      := $(CXX)

CFLAGS  := -g -Wall -O2 -ffunction-sections $(ARCH) $(DEFINES)
CFLAGS  += $(INCLUDE) -D__SWITCH__

CXXFLAGS := $(CFLAGS) -std=gnu++17 -fno-exceptions -fno-rtti
ASFLAGS  := -g $(ARCH)
LDFLAGS  := -specs="$(CURDIR)/switch.specs" -g $(ARCH) -Wl,-Map,$(notdir $*.map)
LDFLAGS  += -Wl,--allow-multiple-definition -Wl,-z,notext
# switch.specs points the linker at our own switch.ld. It keeps .rodata in the
# writable part of the NRO. Rust tables of pointers need a relocation, and the
# loader kills the program when a relocation writes to the read-only part.

# RUSTLIB is passed by scripts/build-nro.sh: the fnac-runtime static library
# built for aarch64-unknown-none (Rust, no_std).
LIBS     := "$(RUSTLIB)" -ldeko3d -lnx -lm

# Make needs spaces escaped inside a prerequisite list.
empty :=
space := $(empty) $(empty)
RUSTLIB_DEP := $(subst $(space),\$(space),$(RUSTLIB))

LIBDIRS  := $(PORTLIBS) $(LIBNX)

INCLUDE  := $(foreach dir,$(INCLUDES),-I"$(CURDIR)/$(dir)") \
            $(foreach dir,$(LIBDIRS),-I"$(dir)/include")
LIBPATHS := $(foreach dir,$(LIBDIRS),-L"$(dir)/lib")

NROFLAGS := --nacp="$(CURDIR)/$(TARGET).nacp" --icon="$(APP_ICON)"

CFILES   := $(foreach dir,$(SOURCES),$(wildcard $(dir)/*.c))
CPPFILES := $(foreach dir,$(SOURCES),$(wildcard $(dir)/*.cpp))
OFILES   := $(patsubst source/%.cpp,$(BUILD)/%.o,$(CPPFILES)) \
            $(patsubst source/%.c,$(BUILD)/%.o,$(CFILES))
# Shaders are embedded as C arrays: Eden starts homebrew with no argv[0],
# which makes romfsInit fail, so the NRO must not depend on romfs.
SHADER_H := source/shaders_data.h

.PHONY: all clean

all: $(TARGET).nro

$(BUILD):
	@mkdir -p "$@"

$(BUILD)/%.o: source/%.cpp | $(BUILD)
	@echo $(notdir $<)
	@$(CXX) $(CXXFLAGS) $(INCLUDE) -MMD -MP -c "$<" -o "$@"

$(BUILD)/%.o: source/%.c | $(BUILD)
	@echo $(notdir $<)
	@$(CC) $(CFLAGS) $(INCLUDE) -MMD -MP -c "$<" -o "$@"

$(SHADER_H): source/sprite_vsh.glsl source/sprite_fsh.glsl ../scripts/gen-shaders.sh
	@echo {shaders} sprite_vsh + sprite_fsh
	@sh "../scripts/gen-shaders.sh"

$(BUILD)/main.o: $(SHADER_H)

$(TARGET).elf: $(OFILES) $(RUSTLIB_DEP)
	@echo linking $(notdir $@)
	@$(LD) $(LDFLAGS) $(OFILES) $(LIBPATHS) $(LIBS) -o "$@"

$(TARGET).nro: $(TARGET).elf $(TARGET).nacp
	@elf2nro "$(TARGET).elf" "$@" $(NROFLAGS)
	@echo built ... $(notdir $@)

-include $(OFILES:.o=.d)

clean:
	@echo clean ...
	@rm -fr "$(BUILD)" "$(TARGET).nro" "$(TARGET).nacp" "$(TARGET).elf" "$(TARGET).lst"
