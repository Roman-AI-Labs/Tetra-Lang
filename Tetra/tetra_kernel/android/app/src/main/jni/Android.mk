LOCAL_PATH := $(call my-dir)
include $(CLEAR_VARS)
LOCAL_MODULE    := tetrakernel
LOCAL_SRC_FILES := tetrakernel_android.c
LOCAL_CFLAGS    := -std=c11 -Wall -Wextra -Werror -Wpedantic -Wshadow -Wconversion -Wcast-align -Wformat=2 -Wno-unused-parameter -O2 -DNDEBUG -D_GNU_SOURCE -DTK_VERSION=\"0.1.0\" -DTK_VERSION_MAJOR=0 -DTK_VERSION_MINOR=1 -DTK_VERSION_PATCH=0
ifeq ($(TARGET_ARCH_ABI),arm64-v8a)
    LOCAL_CFLAGS += -D__ARM_NEON -march=armv8-a+simd
endif
LOCAL_LDLIBS    := -llog -ldl
LOCAL_C_INCLUDES := $(LOCAL_PATH)/include
include $(BUILD_SHARED_LIBRARY)
