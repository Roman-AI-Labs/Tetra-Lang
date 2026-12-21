# TetraKernel Android Makefile
# Targets: all (APK), icons, ndk-build, termux, clean, help
PROJECT := tetrakernel-android
VERSION := 0.1.0
APP_DIR := app
JNI_DIR := $(APP_DIR)/src/main/jni
BUILD_DIR := build
NDK_DIR := $(ANDROID_NDK_HOME)
TOOLCHAIN := $(NDK_DIR)/toolchains/llvm/prebuilt/linux-x86_64
CC_ARM64 := $(TOOLCHAIN)/bin/aarch64-linux-android26-clang
STRIP := $(TOOLCHAIN)/bin/llvm-strip
CFLAGS := -std=c11 -fPIC -O2 -DNDEBUG -Wall -Wextra -Werror -Wpedantic -Wshadow -Wconversion -Wno-unused-parameter -I$(JNI_DIR)/include -DTK_VERSION=\"$(VERSION)\" -DTK_VERSION_MAJOR=0 -DTK_VERSION_MINOR=1 -DTK_VERSION_PATCH=0 -march=armv8-a+simd -D__ARM_NEON
LDFLAGS := -shared -ldl -llog

.PHONY: all icons ndk-build termux clean help

all: icons
	@echo "=== Building TetraKernel APK v$(VERSION) ==="
	@if [ -z "$(ANDROID_HOME)" ]; then echo "ERROR: ANDROID_HOME not set"; exit 1; fi
	@if [ -z "$(ANDROID_NDK_HOME)" ]; then echo "ERROR: ANDROID_NDK_HOME not set"; exit 1; fi
	@gradle assembleDebug
	@echo "=== APK ready ==="

icons:
	@python3 gen_icons.py

ndk-build: $(JNI_DIR)/tetrakernel_android.c $(JNI_DIR)/include/tetrakernel.h
	@mkdir -p $(BUILD_DIR)/lib/arm64-v8a
	$(CC_ARM64) $(CFLAGS) $(LDFLAGS) -o $(BUILD_DIR)/lib/arm64-v8a/libtetrakernel.so $(JNI_DIR)/tetrakernel_android.c
	$(STRIP) $(BUILD_DIR)/lib/arm64-v8a/libtetrakernel.so
	@echo "Built: $(BUILD_DIR)/lib/arm64-v8a/libtetrakernel.so"

termux: $(JNI_DIR)/tetrakernel_android.c $(JNI_DIR)/include/tetrakernel.h
	@mkdir -p $(BUILD_DIR)/termux
	$(CC_ARM64) $(CFLAGS) $(LDFLAGS) -o $(BUILD_DIR)/termux/libtetrakernel.so $(JNI_DIR)/tetrakernel_android.c
	@echo "Termux build ready: $(BUILD_DIR)/termux/libtetrakernel.so"

clean:
	@rm -rf $(BUILD_DIR) $(APP_DIR)/build $(APP_DIR)/.cxx

help:
	@echo "TetraKernel Android v$(VERSION)"
	@echo "  all       - full APK build (needs SDK+NDK+Gradle)"
	@echo "  icons     - regenerate mipmap icons"
	@echo "  ndk-build - build .so only (standalone NDK)"
	@echo "  termux    - build for Termux"
