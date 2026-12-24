#!/usr/bin/env python3
"""Fix tetra-generated Rust and wrap with a timing harness."""
from __future__ import annotations

import re
import sys
from pathlib import Path


def main() -> None:
    if len(sys.argv) < 2:
        print("Usage: fixup_tetra_gen.py <path/to/main.rs> [bench_name]", file=sys.stderr)
        sys.exit(2)

    path = Path(sys.argv[1])
    bench_name = sys.argv[2] if len(sys.argv) > 2 else "tetra"
    text = path.read_text()

    # Convert crate-level attrs (invalid after harness preamble) to item attrs.
    # Must cover every #![allow(...)] the compiler may emit (e.g. unused_parens),
    # otherwise rustc hard-errors: "inner attribute is not permitted following an outer attribute".
    text = re.sub(r"#!\[allow\(([^\]]*)\)\]", r"#[allow(\1)]", text)

    # Drop any previous harness / entry point / main so re-runs are idempotent.
    text = re.sub(
        r"(?ms)^// Tetra Benchmark Timing Harness.*?^use std::hint::black_box;\s*",
        "",
        text,
    )
    idx = text.find("// Tetra entry point")
    if idx >= 0:
        text = text[:idx]
    text = re.sub(r"(?ms)^fn main\(\)\s*\{.*?^\}\s*$", "", text)

    variants = []
    for match in re.finditer(r"\bfn\s+(bench_\w+)\s*\(", text):
        name = match.group(1)
        if name not in variants:
            variants.append(name)
    if not variants:
        print("ERROR: No benchmark variants found", file=sys.stderr)
        sys.exit(1)

    family = {
        "4d_math": {"warmup": 10, "iters": 50},
        "compute": {"warmup": 5, "iters": 50},
        "serialization": {"warmup": 10, "iters": 50},
        "relay": {"warmup": 10, "iters": 50},
        "phase": {"warmup": 10, "iters": 50},
        "native": {"warmup": 10, "iters": 50},
        "native_benchmark": {"warmup": 10, "iters": 50},
    }.get(bench_name, {"warmup": 5, "iters": 20})
    warmup = family["warmup"]
    iters = family["iters"]

    lines = [
        "// Tetra Benchmark Timing Harness",
        "#[allow(non_snake_case)]",
        "#[allow(unused_imports)]",
        "#[allow(unused_variables)]",
        "#[allow(dead_code)]",
        "#[allow(unused_mut)]",
        "#[allow(unused_assignments)]",
        "use std::time::Instant;",
        "use std::hint::black_box;",
        "",
        text.rstrip(),
        "",
        "fn main() {",
        '    let warmup: u64 = if std::env::var("QUICK").is_ok() { 3 } else { %d };' % warmup,
        '    let iters: u64 = if std::env::var("QUICK").is_ok() { 20 } else { %d };' % iters,
        "    let mut results: Vec<(String, f64)> = Vec::new();",
        "",
    ]

    for variant in variants:
        vname = variant[len("bench_"):] if variant.startswith("bench_") else variant
        lines.extend(
            [
                f"    // --- {variant} ---",
                "    let mut _acc = 0.0f64;",
                f"    for _s in 0..warmup {{ _acc += {variant}(_s as f64); }}",
                "    black_box(_acc);",
                f"    let start_{variant} = Instant::now();",
                "    _acc = 0.0;",
                f"    for _s in 0..iters {{ _acc += black_box({variant}(_s as f64)); }}",
                "    black_box(_acc);",
                f"    let elapsed_{variant} = start_{variant}.elapsed().as_secs_f64();",
                f'    results.push(("{vname}".to_string(), elapsed_{variant}));',
                "",
            ]
        )

    # Build JSON printer without fighting Python %-format on Rust format strings.
    json_fmt = (
        '{{\\"benchmark\\":\\"' + bench_name + '\\",'
        '\\"variant\\":\\"{}\\",'
        '\\"language\\":\\"Tetra\\",'
        '\\"elapsed_sec\\":{:.6},'
        '\\"iterations\\":{},'
        '\\"throughput_ops_per_sec\\":{:.0}}}'
    )
    lines.extend(
        [
            '    println!("---JSON-START---");',
            '    print!("[");',
            "    let mut first = true;",
            "    for (name, elapsed) in &results {",
            '        if !first { print!(","); }',
            "        first = false;",
            "        let throughput = if *elapsed > 0.0 { iters as f64 / *elapsed } else { 0.0 };",
            f'        println!("{json_fmt}", name, elapsed, iters, throughput);',
            "    }",
            '    println!("]");',
            '    println!("---JSON-END---");',
            "}",
            "",
        ]
    )

    path.write_text("\n".join(lines))
    print(f"harness written ({len(variants)} variants, bench={bench_name})", file=sys.stderr)


if __name__ == "__main__":
    main()
