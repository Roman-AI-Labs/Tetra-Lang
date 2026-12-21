# ============================================================================
# TetraKernel Makefile
# Build system for the TetraKernel user-space performance & IPC layer.
#
# Targets:
#   all     - build release libtetrakernel.so + tetrakernel-run
#   test    - build & run M1 tests (debug)
#   test-m2 - build & run M2 injection tests
#   asan    - build & run with AddressSanitizer
#   ubsan   - build & run with UndefinedBehaviorSanitizer
#   tsan    - build & run with ThreadSanitizer
#   bench   - build & run benchmarks in release
#   clean   - remove build artifacts
# ============================================================================

PROJECT    := tetrakernel
VERSION    := 0.1.0
VERSION_MAJOR := 0
VERSION_MINOR := 1
VERSION_PATCH := 0

SRC_DIR    := .
INCLUDE_DIR := $(SRC_DIR)/include
BUILD_DIR  := build
TEST_DIR   := tests
BENCH_DIR  := benchmarks
BIN_DIR    := bin
PYTHON_DIR := python

CC         := gcc
BASE_CFLAGS := -std=c11 -fPIC -I$(INCLUDE_DIR) -DTK_VERSION=\"$(VERSION)\"
BASE_CFLAGS += -DTK_VERSION_MAJOR=$(VERSION_MAJOR) -DTK_VERSION_MINOR=$(VERSION_MINOR)
BASE_CFLAGS += -DTK_VERSION_PATCH=$(VERSION_PATCH)
WARN       := -Wall -Wextra -Werror -Wpedantic -Wshadow -Wconversion \
             -Wcast-align -Wformat=2 -Wstrict-prototypes -Wmissing-prototypes \
             -Wno-unused-parameter

OPT_REL    := -O2 -DNDEBUG -flto
OPT_DBG    := -O0 -g -DDEBUG

SAN_ASAN   := -fsanitize=address -fno-omit-frame-pointer
SAN_UBSAN  := -fsanitize=undefined -fno-sanitize-recover=all
SAN_TSAN   := -fsanitize=thread

CORE_SRC       := $(SRC_DIR)/src/tetrakernel.c
AVX2_SRC       := $(SRC_DIR)/src/tetrakernel_avx2.c
ALL_CORE       := $(CORE_SRC) $(AVX2_SRC)
TEST_SRCS      := $(wildcard $(TEST_DIR)/test_*.c)
BENCH_SRCS     := $(wildcard $(BENCH_DIR)/ben_*.c)

LIB_TARGET     := $(BUILD_DIR)/lib$(PROJECT).so
WRAPPER_SRC    := $(BIN_DIR)/tetrakernel-run.c
WRAPPER_BIN    := $(BUILD_DIR)/tetrakernel-run

# AVX2 object compiled with -mavx2, separate TU for runtime dispatch
AVX2_CFLAGS    := -mavx2
AVX2_OBJ       := $(BUILD_DIR)/tetrakernel_avx2.o

# Default
.PHONY: all
all: $(LIB_TARGET) $(WRAPPER_BIN)

$(BUILD_DIR):
	mkdir -p $(BUILD_DIR)

$(AVX2_OBJ): $(AVX2_SRC) $(INCLUDE_DIR)/tetrakernel.h | $(BUILD_DIR)
	$(CC) $(BASE_CFLAGS) $(WARN) $(OPT_REL) $(AVX2_CFLAGS) -c -o $@ $<

$(LIB_TARGET): $(CORE_SRC) $(AVX2_OBJ) $(INCLUDE_DIR)/tetrakernel.h | $(BUILD_DIR)
	$(CC) $(BASE_CFLAGS) $(WARN) $(OPT_REL) -shared -o $@ $(CORE_SRC) $(AVX2_OBJ) -ldl -lpthread -lrt

# M2: tetrakernel-run wrapper
$(WRAPPER_BIN): $(WRAPPER_SRC) | $(BUILD_DIR)
	$(CC) $(BASE_CFLAGS) $(WARN) $(OPT_REL) -o $@ $<

# Test helper objects
$(BUILD_DIR)/tetrakernel.o: $(CORE_SRC) $(INCLUDE_DIR)/tetrakernel.h | $(BUILD_DIR)
	$(CC) $(CFLAGS) -c -o $@ $<

$(BUILD_DIR)/tetrakernel_avx2_dbg.o: $(AVX2_SRC) $(INCLUDE_DIR)/tetrakernel.h | $(BUILD_DIR)
	$(CC) $(CFLAGS) $(AVX2_CFLAGS) -c -o $@ $<

# Helper: build test binary with custom CFLAGS
define build_test_binary
$$(BUILD_DIR)/test_tetrakernel$(1): $$(TEST_DIR)/test_tetrakernel.c $$(BUILD_DIR)/tetrakernel$(1).o $$(BUILD_DIR)/tetrakernel_avx2$(1).o $$(INCLUDE_DIR)/tetrakernel.h | $$(BUILD_DIR)
	$$(CC) $$(CFLAGS) -o $$@ $$< $$(BUILD_DIR)/tetrakernel$(1).o $$(BUILD_DIR)/tetrakernel_avx2$(1).o -ldl -lpthread -lrt
endef

$(eval $(call build_test_binary,))
$(eval $(call build_test_binary,.asan))
$(eval $(call build_test_binary,.ubsan))
$(eval $(call build_test_binary,.tsan))

# Sanitizer object files — compiled with both debug and sanitizer flags
$(BUILD_DIR)/tetrakernel.asan.o: $(CORE_SRC) $(INCLUDE_DIR)/tetrakernel.h | $(BUILD_DIR)
	$(CC) $(BASE_CFLAGS) $(WARN) $(OPT_DBG) $(SAN_ASAN) -c -o $@ $<

$(BUILD_DIR)/tetrakernel_avx2.asan.o: $(AVX2_SRC) $(INCLUDE_DIR)/tetrakernel.h | $(BUILD_DIR)
	$(CC) $(BASE_CFLAGS) $(WARN) $(OPT_DBG) $(SAN_ASAN) $(AVX2_CFLAGS) -c -o $@ $<

$(BUILD_DIR)/tetrakernel.ubsan.o: $(CORE_SRC) $(INCLUDE_DIR)/tetrakernel.h | $(BUILD_DIR)
	$(CC) $(BASE_CFLAGS) $(WARN) $(OPT_DBG) $(SAN_UBSAN) -c -o $@ $<

$(BUILD_DIR)/tetrakernel_avx2.ubsan.o: $(AVX2_SRC) $(INCLUDE_DIR)/tetrakernel.h | $(BUILD_DIR)
	$(CC) $(BASE_CFLAGS) $(WARN) $(OPT_DBG) $(SAN_UBSAN) $(AVX2_CFLAGS) -c -o $@ $<

$(BUILD_DIR)/tetrakernel.tsan.o: $(CORE_SRC) $(INCLUDE_DIR)/tetrakernel.h | $(BUILD_DIR)
	$(CC) $(BASE_CFLAGS) $(WARN) $(OPT_DBG) $(SAN_TSAN) -c -o $@ $<

$(BUILD_DIR)/tetrakernel_avx2.tsan.o: $(AVX2_SRC) $(INCLUDE_DIR)/tetrakernel.h | $(BUILD_DIR)
	$(CC) $(BASE_CFLAGS) $(WARN) $(OPT_DBG) $(SAN_TSAN) $(AVX2_CFLAGS) -c -o $@ $<

# Test (debug)
.PHONY: test
test: CFLAGS := $(BASE_CFLAGS) $(WARN) $(OPT_DBG)
test: CORE_SRC_FOR_O := $(CORE_SRC)
test: $(BUILD_DIR)/test_tetrakernel
	@echo "RUN: $<"
	@$<

# Sanitizer: asan
.PHONY: asan
asan: CFLAGS := $(BASE_CFLAGS) $(WARN) $(OPT_DBG) $(SAN_ASAN)
asan: $(BUILD_DIR)/test_tetrakernel.asan
	@echo "RUN ASAN: $<"
	$<

# Sanitizer: ubsan
.PHONY: ubsan
ubsan: CFLAGS := $(BASE_CFLAGS) $(WARN) $(OPT_DBG) $(SAN_UBSAN)
ubsan: $(BUILD_DIR)/test_tetrakernel.ubsan
	@echo "RUN UBSAN: $<"
	$<

# Sanitizer: tsan
.PHONY: tsan
tsan: CFLAGS := $(BASE_CFLAGS) $(WARN) $(OPT_DBG) $(SAN_TSAN)
tsan: $(BUILD_DIR)/test_tetrakernel.tsan
	@echo "RUN TSAN: $<"
	$<

# Benchmarks
.PHONY: bench
bench: $(LIB_TARGET)
	@set -e; \
	for b_src in $(BENCH_SRCS); do \
		b_name=$$(basename $$b_src .c); \
		bin=$(BUILD_DIR)/$${b_name}; \
		$(CC) $(BASE_CFLAGS) $(WARN) $(OPT_REL) -o $$bin $$b_src -L$(BUILD_DIR) -ltetrakernel -ldl -lpthread -lrt -Wl,-rpath,$(BUILD_DIR); \
		echo "BENCH: $$bin"; \
		$$bin; \
	done

# A/B benchmark comparison harness (M4)
.PHONY: bench-ab
bench-ab: $(LIB_TARGET)
	@echo "=== A/B Benchmark Harness ==="
	@bash $(BENCH_DIR)/ab_bench.sh

# Install
.PHONY: install
install:
	@echo "Running install_tetrakernel.sh..."
	@bash $(SRC_DIR)/install_tetrakernel.sh

# Install (user-local, no sudo)
.PHONY: install-user
install-user:
	@echo "Running install_tetrakernel.sh --user..."
	@bash $(SRC_DIR)/install_tetrakernel.sh --user

# Uninstall
.PHONY: uninstall
uninstall:
	@echo "Running install_tetrakernel.sh --uninstall..."
	@bash $(SRC_DIR)/install_tetrakernel.sh --uninstall

# Clean
.PHONY: clean
clean:
	rm -rf $(BUILD_DIR)

# Help
.PHONY: help
help:
	@echo "TetraKernel v$(VERSION) build targets:"
	@echo "  all         - build libtetrakernel.so + tetrakernel-run"
	@echo "  test        - build & run M1 tests"
	@echo "  test-m2     - build & run M2 injection tests"
	@echo "  asan        - build & run with AddressSanitizer"
	@echo "  ubsan       - build & run with UndefinedBehaviorSanitizer"
	@echo "  tsan        - build & run with ThreadSanitizer"
	@echo "  bench       - build & run all 4 benchmarks"
	@echo "  bench-ab    - run A/B comparison harness"
	@echo "  install     - system-wide install (sudo)"
	@echo "  install-user- install to ~/.local (no sudo)"
	@echo "  uninstall   - remove all installed files"
	@echo "  clean       - remove build artifacts"
	@echo ""
	@echo "Kill-switch: TK_DISABLE=1 / TK_ENABLE=0 at runtime"

