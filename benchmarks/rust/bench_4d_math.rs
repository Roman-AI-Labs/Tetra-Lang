/// bench_4d_math.rs — 4D Vector & Geometric Math Benchmark (Rust)
///
/// Matches the C benchmark: normalization, dot products, 4D cross product,
/// rotation, multivector operations.

use std::time::{Duration, Instant};

const VEC_COUNT: usize = 10000;
const WARMUP_ITERS: u64 = 100;
const TIMED_ITERS: u64 = 1000;

#[derive(Debug, Clone, Copy)]
struct Vector4D {
    x: f64, y: f64, z: f64, w: f64,
}

impl Vector4D {
    fn new(x: f64, y: f64, z: f64, w: f64) -> Self {
        Self { x, y, z, w }
    }

    fn magnitude(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z + self.w * self.w).sqrt()
    }

    fn normalize(self) -> Self {
        let mag = self.magnitude();
        if mag != 0.0 {
            Self { x: self.x / mag, y: self.y / mag, z: self.z / mag, w: self.w / mag }
        } else {
            self
        }
    }

    fn dot(self, other: &Vector4D) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z + self.w * other.w
    }

    /// 4D cross product analogue (3 vectors → orthogonal vector)
    fn cross_4d(a: &Vector4D, b: &Vector4D, c: &Vector4D) -> Vector4D {
        Vector4D {
            x: a.y*(b.z*c.w - b.w*c.z) - a.z*(b.y*c.w - b.w*c.y) + a.w*(b.y*c.z - b.z*c.y),
            y: -(a.x*(b.z*c.w - b.w*c.z) - a.z*(b.x*c.w - b.w*c.x) + a.w*(b.x*c.z - b.z*c.x)),
            z: a.x*(b.y*c.w - b.w*c.y) - a.y*(b.x*c.w - b.w*c.x) + a.w*(b.x*c.y - b.y*c.x),
            w: -(a.x*(b.y*c.z - b.z*c.y) - a.y*(b.x*c.z - b.z*c.x) + a.z*(b.x*c.y - b.y*c.x)),
        }
    }

    fn rotate_xy(&self, angle: f64) -> Vector4D {
        let (c, s) = (angle.cos(), angle.sin());
        Vector4D {
            x: self.x * c - self.y * s,
            y: self.x * s + self.y * c,
            z: self.z,
            w: self.w,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Multivector4D {
    scalar: f64, e1: f64, e2: f64, e3: f64, e4: f64,
    e12: f64, e13: f64, e14: f64, e23: f64, e24: f64, e34: f64,
    e123: f64, e124: f64, e134: f64, e234: f64, e1234: f64,
}

impl Multivector4D {
    fn geometric_product(&self, rhs: &Multivector4D) -> Multivector4D {
        Multivector4D {
            scalar: self.scalar * rhs.scalar,
            e1: self.scalar * rhs.e1 + self.e1 * rhs.scalar,
            e2: self.scalar * rhs.e2 + self.e2 * rhs.scalar,
            e3: self.scalar * rhs.e3 + self.e3 * rhs.scalar,
            e4: self.scalar * rhs.e4 + self.e4 * rhs.scalar,
            e12: self.scalar * rhs.e12 + self.e12 * rhs.scalar,
            e13: self.scalar * rhs.e13 + self.e13 * rhs.scalar,
            e14: self.scalar * rhs.e14 + self.e14 * rhs.scalar,
            e23: self.scalar * rhs.e23 + self.e23 * rhs.scalar,
            e24: self.scalar * rhs.e24 + self.e24 * rhs.scalar,
            e34: self.scalar * rhs.e34 + self.e34 * rhs.scalar,
            e123: self.scalar * rhs.e123 + self.e123 * rhs.scalar,
            e124: self.scalar * rhs.e124 + self.e124 * rhs.scalar,
            e134: self.scalar * rhs.e134 + self.e134 * rhs.scalar,
            e234: self.scalar * rhs.e234 + self.e234 * rhs.scalar,
            e1234: self.scalar * rhs.e1234 + self.e1234 * rhs.scalar,
        }
    }
}

struct BenchResult {
    name: &'static str,
    elapsed: Duration,
    iterations: u64,
}

fn run_bench<F>(name: &'static str, mut f: F, warmup: u64, iters: u64) -> BenchResult
where
    F: FnMut(),
{
    for _ in 0..warmup { f(); }
    let start = Instant::now();
    for _ in 0..iters { f(); }
    let elapsed = start.elapsed();
    BenchResult { name, elapsed, iterations: iters }
}

fn main() {
    // Generate test vectors
    let vectors: Vec<Vector4D> = (0..VEC_COUNT)
        .map(|i| {
            let t = i as f64 / VEC_COUNT as f64;
            Vector4D::new(
                (t * 10.0).sin(),
                (t * 7.0).cos(),
                (t * 13.0 + 1.0).sin(),
                (t * 5.0 + 2.0).cos(),
            )
        })
        .collect();

    let mut results = Vec::new();

    // 1. Normalize
    results.push(run_bench(
        "normalize",
        || {
            let mut sum = 0.0f64;
            for &v in &vectors {
                let nv = v.normalize();
                sum += nv.x + nv.y + nv.z + nv.w;
            }
            std::hint::black_box(sum);
        },
        WARMUP_ITERS, TIMED_ITERS,
    ));

    // 2. Dot product
    results.push(run_bench(
        "dot_product",
        || {
            let mut sum = 0.0f64;
            for i in 0..VEC_COUNT - 1 {
                sum += vectors[i].dot(&vectors[i + 1]);
            }
            std::hint::black_box(sum);
        },
        WARMUP_ITERS, TIMED_ITERS,
    ));

    // 3. Rotate
    let angle_step = 6.28318 / VEC_COUNT as f64;
    results.push(run_bench(
        "rotate_xy",
        || {
            let mut sum = 0.0f64;
            for (i, &v) in vectors.iter().enumerate() {
                let r = v.rotate_xy(angle_step * i as f64);
                sum += r.x + r.y;
            }
            std::hint::black_box(sum);
        },
        WARMUP_ITERS, TIMED_ITERS,
    ));

    // 4. Cross product (4D)
    results.push(run_bench(
        "cross_product_4d",
        || {
            let mut sum = 0.0f64;
            for i in 2..VEC_COUNT {
                let c = Vector4D::cross_4d(&vectors[i-2], &vectors[i-1], &vectors[i]);
                sum += c.x + c.y + c.z + c.w;
            }
            std::hint::black_box(sum);
        },
        WARMUP_ITERS, TIMED_ITERS,
    ));

    // 5. Multivector geometric product
    let mvs: Vec<Multivector4D> = (0..VEC_COUNT)
        .map(|i| {
            let t = i as f64 / VEC_COUNT as f64;
            Multivector4D {
                scalar: (t*5.0).sin(), e1: (t*3.0).cos(), e2: (t*7.0).sin(),
                e3: (t*11.0).cos(), e4: (t*13.0).sin(), e12: (t*17.0).cos(),
                e13: (t*19.0).sin(), e14: (t*23.0).cos(), e23: (t*29.0).sin(),
                e24: (t*31.0).cos(), e34: (t*37.0).sin(), e123: (t*41.0).cos(),
                e124: (t*43.0).sin(), e134: (t*47.0).cos(), e234: (t*53.0).sin(),
                e1234: (t*59.0).cos(),
            }
        })
        .collect();

    results.push(run_bench(
        "multivector_product",
        || {
            let mut sum = 0.0f64;
            for i in (0..VEC_COUNT - 1).step_by(2) {
                let p = mvs[i].geometric_product(&mvs[i + 1]);
                sum += p.scalar + p.e1 + p.e12 + p.e1234;
            }
            std::hint::black_box(sum);
        },
        WARMUP_ITERS, TIMED_ITERS,
    ));

    // 6. All operations combined
    results.push(run_bench(
        "combined_4d_ops",
        || {
            let mut sum = 0.0f64;
            for (i, &v) in vectors.iter().enumerate() {
                let nv = v.normalize();
                let rv = nv.rotate_xy(0.5);
                sum += rv.dot(&Vector4D::new(1.0, 0.0, 0.0, 0.0));
            }
            std::hint::black_box(sum);
        },
        WARMUP_ITERS, TIMED_ITERS,
    ));

    // Print results
    println!("=== Rust Benchmark: 4D Vector & Geometric Math ===");
    println!("Vector count: {}, Iterations: {}\n", VEC_COUNT, TIMED_ITERS);

    for r in &results {
        let secs = r.elapsed.as_secs_f64();
        let throughput = r.iterations as f64 / secs;
        println!(
            "  {:<25}: {:>8.3} s, {:>12.0} iter/s, {:>10.2} M ops/s",
            r.name, secs, throughput, throughput * VEC_COUNT as f64 / 1e6
        );
    }

    // JSON output
    println!("\n---JSON-START---");
    let json_items: Vec<String> = results.iter().map(|r| {
        format!(
            r#"{{"benchmark":"4d_math","variant":"{}","language":"Rust","elapsed_sec":{:.6},"iterations":{},"throughput_ops_per_sec":{:.0},"vector_count":{}}}"#,
            r.name, r.elapsed.as_secs_f64(), r.iterations,
            r.iterations as f64 / r.elapsed.as_secs_f64(),
            VEC_COUNT
        )
    }).collect();
    println!("[{}]", json_items.join(","));
    println!("---JSON-END---");
}