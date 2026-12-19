CC = gcc
CFLAGS = -O2 -Wall -Wextra -std=c11 -D_POSIX_C_SOURCE=199309L
CFLAGS_FAST = -O3 -march=native -flto -Wall -Wextra -std=c11 -D_POSIX_C_SOURCE=199309L
LIBS = -lm

TARGETS = bench_4d_math bench_compute bench_serialization bench_relay

all: $(TARGETS)

%: %.c
	$(CC) $(CFLAGS) -o $@ $< $(LIBS)

%_fast: %.c
	$(CC) $(CFLAGS_FAST) -o $@ $< $(LIBS)

fast: $(TARGETS:%=%_fast)

run: all
	@echo "=== Running C Benchmarks (-O2) ==="
	@for t in $(TARGETS); do \
		echo "--- $$t ---"; \
		./$$t; \
	done

run_fast: fast
	@echo "=== Running C Benchmarks (-O3 -march=native) ==="
	@for t in $(TARGETS:%=%_fast); do \
		echo "--- $$t ---"; \
		./$$t; \
	done

clean:
	rm -f $(TARGETS) $(TARGETS:%=%_fast)

.PHONY: all fast run run_fast clean