#!/usr/bin/env python3
"""Fix tetra-generated Rust: convert inner attrs, remove old main(), add per-variant timing harness."""
import sys, re, os

path = sys.argv[1]
with open(path) as f:
    text = f.read()

# Convert #![allow(...)] inner attrs to #[allow(...)] outer attrs
lines = text.splitlines()
new_lines = []
for line in lines:
    s = line.strip()
    if s == '#![allow(unused_imports)]':
        new_lines.append(line.replace('#![allow', '#[allow'))
    elif s == '#![allow(unused_variables)]':
        new_lines.append(line.replace('#![allow', '#[allow'))
    elif s == '#![allow(dead_code)]':
        new_lines.append(line.replace('#![allow', '#[allow'))
    else:
        new_lines.append(line)
text = '\n'.join(new_lines)
# Remove previously injected timing harness headers and main() functions
text = re.sub(r'(?ms)^// Tetra Benchmark Timing Harness.*?^use std::hint::black_box;\s*', '', text)
text = re.sub(r'(?ms)^fn main\(\)\s*\{.*?^\}\s*$', '', text)


# Remove tetra auto-generated main() block
idx = text.find('// Tetra entry point')
if idx >= 0:
    text = text[:idx]

# Parse main_fn() body to discover benchmark calls
main_idx = text.find('fn main_fn()')
if main_idx < 0:
    print("ERROR: main_fn() not found", file=sys.stderr)
    sys.exit(1)

main_body = text[main_idx:]

# Extract function names called in timed loops:
#   while i < timed { bench_XXX(...); ... }
variants = []
for m in re.finditer(r'while\s+i\s*<\s*timed\s*\{[^}]*?\b(bench_\w+)\s*\(', main_body):
    v = m.group(1)
    if v not in variants:
        variants.append(v)

if not variants:
    # fallback: any bench_* function called
    seen = set()
    for m in re.finditer(r'\b(bench_\w+)\s*\(', main_body):
        if m.group(1) not in seen:
            seen.add(m.group(1))
            variants.append(m.group(1))

if not variants:
    print("ERROR: No benchmark variants found", file=sys.stderr)
    sys.exit(1)

# Determine benchmark family from path or second argument
if len(sys.argv) >= 3:
    bench_name = sys.argv[2]
else:
    bench_name = "tetra"
    for prefix in ['bench_4d_math', 'bench_compute', 'bench_serialization', 'bench_relay', 'bench_phase']:
        if prefix in path:
            bench_name = prefix.replace('bench_', '')
            break
    if bench_name == "tetra":
        fname = os.path.basename(path)
        for prefix in ['bench_4d_math', 'bench_compute', 'bench_serialization', 'bench_relay', 'bench_phase']:
            if prefix in fname:
                bench_name = prefix.replace('bench_', '')
                break

# Match C/Rust iteration counts per benchmark family
# C/Rust: 4d_math=1000, compute=50, serialization=1000, relay=500
# Tetra warmup scaled proportionally
FAMILY_CONFIG = {
    "4d_math":       {"warmup": 100, "iters": 1000, "vec_count": 10000},
    "compute":       {"warmup": 5,   "iters": 50,                  },
    "serialization": {"warmup": 100, "iters": 1000, "rec_count": 10000, "payload_size": 256},
    "relay":         {"warmup": 50,  "iters": 500,  "msg_count": 1000},
    "phase":         {"warmup": 50,  "iters": 500,                 },
}

cfg = FAMILY_CONFIG.get(bench_name, {"warmup": 5, "iters": 20})
warmup = cfg["warmup"]
iters_val = cfg["iters"]

# Build harness
harness = '// Tetra Benchmark Timing Harness\n'
harness += '#[allow(non_snake_case)]\n'
harness += 'use std::time::Instant;\nuse std::hint::black_box;\n\n'
harness += text
harness += '\nfn main() {\n'
harness += f'    let warmup: u64 = if std::env::var("QUICK").is_ok() {{ 3 }} else {{ {warmup} }};\n'
harness += f'    let iters: u64 = if std::env::var("QUICK").is_ok() {{ 20 }} else {{ {iters_val} }};\n'

for key in ["vec_count", "rec_count", "msg_count", "payload_size"]:
    if key in cfg:
        harness += f'    let _{key}: u64 = {cfg[key]};\n'
    else:
        harness += f'    let _{key}: u64 = 0;\n'

harness += '\n    let mut results: Vec<(String, f64)> = Vec::new();\n'

for v in variants:
    vname = v.replace("bench_", "")
    harness += f'''
    // --- {v} ---
    let mut _acc = 0.0f64;
    for _s in 0..warmup {{ _acc += {v}(_s as f64); }}
    black_box(_acc);
    let start_{v} = Instant::now();
    _acc = 0.0;
    for _s in 0..iters {{ _acc += black_box({v}(_s as f64)); }}
    black_box(_acc);
    let elapsed_{v} = start_{v}.elapsed().as_secs_f64();
    results.push(("{vname}".to_string(), elapsed_{v}));
'''

harness += '''
    // Output JSON
    println!("---JSON-START---");
    print!("[");
    let mut first = true;
    for (name, elapsed) in &results {
        if !first { print!(","); }
        first = false;
        let throughput = if *elapsed > 0.0 { iters as f64 / *elapsed } else { 0.0 };
'''

if bench_name == '4d_math':
    harness += '''        println!("{{\\"benchmark\\":\\"4d_math\\",\\"variant\\":\\"{}\\",\\"language\\":\\"Tetra\\",\\"elapsed_sec\\":{:.6},\\"iterations\\":{},\\"throughput_ops_per_sec\\":{:.0},\\"vector_count\\":{}}}",
            name, elapsed, iters, throughput, _vec_count);
'''
elif bench_name == 'compute':
    harness += '''        println!("{{\\"benchmark\\":\\"compute\\",\\"variant\\":\\"{}\\",\\"language\\":\\"Tetra\\",\\"elapsed_sec\\":{:.6},\\"iterations\\":{},\\"throughput_ops_per_sec\\":{:.0}}}",
            name, elapsed, iters, throughput);
'''
elif bench_name == 'serialization':
    harness += '''        println!("{{\\"benchmark\\":\\"serialization\\",\\"variant\\":\\"{}\\",\\"language\\":\\"Tetra\\",\\"elapsed_sec\\":{:.6},\\"iterations\\":{},\\"throughput_ops_per_sec\\":{:.0},\\"record_count\\":{},\\"payload_size\\":{}}}",
            name, elapsed, iters, throughput, _rec_count, _payload_size);
'''
elif bench_name == 'relay':
    harness += '''        println!("{{\\"benchmark\\":\\"relay\\",\\"variant\\":\\"{}\\",\\"language\\":\\"Tetra\\",\\"elapsed_sec\\":{:.6},\\"iterations\\":{},\\"throughput_ops_per_sec\\":{:.0},\\"message_count\\":{}}}",
            name, elapsed, iters, throughput, _msg_count);
'''
elif bench_name == 'phase':
    harness += '''        println!("{{\\"benchmark\\":\\"phase\\",\\"variant\\":\\"{}\\",\\"language\\":\\"Tetra\\",\\"elapsed_sec\\":{:.6},\\"iterations\\":{},\\"throughput_ops_per_sec\\":{:.0}}}",
            name, elapsed, iters, throughput);
'''
else:
    harness += '''        println!("{{\\"benchmark\\":\\"tetra\\",\\"variant\\":\\"{}\\",\\"language\\":\\"Tetra\\",\\"elapsed_sec\\":{:.6},\\"iterations\\":{},\\"throughput_ops_per_sec\\":{:.0}}}",
            name, elapsed, iters, throughput);
'''
harness += '    }\n'
harness += '    println!("]");\n'
harness += '    println!("---JSON-END---");\n'
harness += '}\n'

with open(path, 'w') as f:
    f.write(harness)

