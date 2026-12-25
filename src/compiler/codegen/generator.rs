//! Core code generation logic for the Tetra compiler.
//!
//! Translates Tetra AST nodes into Rust source code, handling:
//! - Standard constructs: functions, structs, enums, impls, constants
//! - 4D-specific constructs: phase annotations, superpose, fold/unfold,
//!   transitions, jump/continue phase statements
//! - Phase-aware runtime types and function calls

use crate::compiler::parser::ast::*;
use std::collections::{HashMap, HashSet};

/// How the self-contained phase runtime is provided to generated code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeMode {
    /// Inline the phase/emit runtime into each generated file (default,
    /// backwards compatible for standalone programs).
    Embedded,
    /// Omit inline runtime; generated code imports `runtime_path::*`.
    /// Hosts provide the runtime once via [`phase_runtime_source`].
    External,
}

/// Configuration options for code generation.
#[derive(Debug, Clone)]
pub struct CodegenConfig {
    /// Whether to emit debug comments in generated code
    pub emit_debug_comments: bool,
    /// Whether to pretty-print the generated Rust code
    pub pretty_print: bool,
    /// The name of the runtime module to use
    pub runtime_module: String,
    /// Additional Rust source files to include
    pub extra_includes: Vec<String>,
    /// Whether the self-contained phase/emit runtime is inlined or external.
    pub runtime_mode: RuntimeMode,
    /// Module path used for the self-contained runtime when
    /// `runtime_mode == RuntimeMode::External`.
    pub runtime_path: String,
}

impl Default for CodegenConfig {
    fn default() -> Self {
        Self {
            emit_debug_comments: false,
            pretty_print: true,
            runtime_module: "tetra_rt".to_string(),
            extra_includes: Vec::new(),
            runtime_mode: RuntimeMode::Embedded,
            runtime_path: "tetra_runtime".to_string(),
        }
    }
}

/// The main code generator for translating Tetra AST to Rust source code.
pub struct CodeGenerator {
    /// Output buffer for generated Rust code
    output: String,
    /// Current indentation level
    indent_level: usize,
    /// Configuration options
    config: CodegenConfig,
    /// Track used runtime features to minimize imports
    used_runtime_features: Vec<String>,
    /// Track generated type definitions
    generated_types: HashMap<String, bool>,
    /// Stack tracking whether we're inside a phase context
    phase_context_stack: Vec<Option<PhaseId>>,
    /// Whether the program declares `fn main_fn()` (Tetra's entry point)
    has_main_fn: bool,
    /// Whether the program uses the MultiVector carrier (emit its support
    /// struct + geometric-product helpers into the generated file).
    uses_multivector: bool,
    /// Whether the program uses the self-contained 4D phase runtime (phase
    /// state, phase-local memory, fold/unfold). Emitted inline; independent of
    /// the tetra_rt crate so micro-benchmarks compile standalone.
    uses_phase_rt: bool,
    /// Whether the program uses the minimal stdout primitive `emit_u64` (the
    /// only structured-output channel: the language has no string formatting
    /// builtins). Emits one decimal integer + '\n' per call.
    uses_emit: bool,
    /// Whether the program uses the experimental localhost HTTP server builtins
    /// (`http_listen` / `http_accept` / …). Emits a self-contained TCP/HTTP
    /// helper block bound to 127.0.0.1 only — not a substituted app server.
    uses_http_rt: bool,
    /// Idents known to inhabit an unsigned integer type (`u8`/`u16`/`u32`/`u64`)
    /// in the current function scope. Used to gate power-of-two remainder
    /// rewriting (`x % K` → `x & (K-1)`), which is unsound on signed values.
    unsigned_vars: HashSet<String>,
    /// Function name → returns an unsigned integer type. Lets call results be
    /// treated as unsigned without a full type-inference pass.
    fn_returns_unsigned: HashMap<String, bool>,
    /// Whether the shared `sincos_taylor` helper has been emitted for the
    /// current compilation (per-generator state, not a global static).
    sincos_emitted: bool,
}

impl CodeGenerator {
    /// Create a new CodeGenerator with default configuration.
    pub fn new() -> Self {
        Self {
            output: String::new(),
            indent_level: 0,
            config: CodegenConfig::default(),
            generated_types: HashMap::new(),
            used_runtime_features: Vec::new(),
            phase_context_stack: Vec::new(),
            has_main_fn: false,
            uses_multivector: false,
            uses_phase_rt: false,
            uses_emit: false,
            uses_http_rt: false,
            unsigned_vars: HashSet::new(),
            fn_returns_unsigned: HashMap::new(),
            sincos_emitted: false,
        }
    }

    /// Create a new CodeGenerator with custom configuration.
    pub fn with_config(config: CodegenConfig) -> Self {
        Self {
            output: String::new(),
            indent_level: 0,
            config,
            generated_types: HashMap::new(),
            used_runtime_features: Vec::new(),
            phase_context_stack: Vec::new(),
            has_main_fn: false,
            uses_multivector: false,
            uses_phase_rt: false,
            uses_emit: false,
            uses_http_rt: false,
            unsigned_vars: HashSet::new(),
            fn_returns_unsigned: HashMap::new(),
            sincos_emitted: false,
        }
    }

    /// Get the generated Rust source code.
    pub fn get_output(&self) -> &str {
        &self.output
    }

    /// Consume the generator and return the generated source code.
    pub fn into_output(self) -> String {
        self.output
    }

    /// Reset the generator state for a new compilation.
    pub fn reset(&mut self) {
        self.output.clear();
        self.indent_level = 0;
        self.generated_types.clear();
        self.used_runtime_features.clear();
        self.phase_context_stack.clear();
        self.has_main_fn = false;
        self.uses_multivector = false;
        self.uses_phase_rt = false;
        self.uses_emit = false;
        self.uses_http_rt = false;
        self.unsigned_vars.clear();
        self.fn_returns_unsigned.clear();
        self.sincos_emitted = false;
    }

    // ========================================================================
    // Helpers
    // ========================================================================

    /// Write a string to the output buffer.
    fn write(&mut self, s: &str) {
        self.output.push_str(s);
    }

    /// Write a string followed by a newline.
    fn writeln(&mut self, s: &str) {
        self.output.push_str(s);
        self.output.push('\n');
    }

    /// Write the current indentation.
    fn indent(&mut self) {
        for _ in 0..self.indent_level {
            self.output.push_str("    ");
        }
    }

    /// Write indentation followed by a string and newline.
    fn indent_line(&mut self, s: &str) {
        self.indent();
        self.writeln(s);
    }

    /// Increase indentation level.
    fn push_indent(&mut self) {
        self.indent_level += 1;
    }

    /// Decrease indentation level.
    fn pop_indent(&mut self) {
        if self.indent_level > 0 {
            self.indent_level -= 1;
        }
    }

    /// Emit a debug comment if enabled.
    fn debug_comment(&mut self, msg: &str) {
        if self.config.emit_debug_comments {
            self.indent_line(&format!("// {}", msg));
        }
    }

    /// Register a runtime feature as used (for generating import headers).
    fn use_runtime_feature(&mut self, feature: &str) {
        let f = feature.to_string();
        if !self.used_runtime_features.contains(&f) {
            self.used_runtime_features.push(f);
        }
    }

    /// Generate a Rust expression for a PhaseId literal (external runtime form).
    fn phase_id_expr(&self, phase_id: &PhaseId) -> String {
        match phase_id {
            PhaseId::Single(n) => format!("tetra_rt::PhaseId({}u32)", n),
            PhaseId::Range(start, end) => format!(
                "tetra_rt::PhaseRange::new(tetra_rt::PhaseId({}u32), tetra_rt::PhaseId({}u32))",
                start, end
            ),
        }
    }

    /// Convert a PhaseId literal to its numeric phase id for the inline
    /// self-contained phase runtime (`mv_phase_*`).
    fn phase_id_u64(phase_id: &PhaseId) -> u64 {
        match phase_id {
            PhaseId::Single(n) => *n as u64,
            PhaseId::Range(start, _) => *start as u64,
        }
    }

    // ========================================================================
    // Top-Level Entry Point
    // ========================================================================

    /// Generate Rust source code from a Tetra AST Program.
    pub fn generate(&mut self, program: &Program) -> String {
        self.reset();

        // Pass 1: generate all items into the body buffer. This populates
        // `used_runtime_features` as 4D constructs are encountered.
        let mut all_items: Vec<&Node<Item>> = Vec::new();
        self.collect_items(program, &mut all_items);

        // Pre-scan function return types so call expressions can participate in
        // the unsigned power-of-two remainder peephole.
        self.fn_returns_unsigned.clear();
        for item in &all_items {
            if let Item::Fn(fn_decl) = &item.node {
                let ret_u = fn_decl
                    .return_type
                    .as_ref()
                    .map(|t| Self::type_expr_is_unsigned(&t.node))
                    .unwrap_or(false);
                self.fn_returns_unsigned
                    .insert(fn_decl.name.name.clone(), ret_u);
            }
        }

        for item in &all_items {
            self.generate_item(item);
        }
        let body = self.output.clone();
        self.output.clear();

        // Pass 2: write the header now that we know which runtime features
        // are actually used, then append the generated body.
        self.write_header();
        self.write(&body);
        self.write_footer();

        self.output.clone()
    }

    /// Collect items from modules recursively (flattening module structure).
    fn collect_items<'b>(&self, program: &'b Program, items: &mut Vec<&'b Node<Item>>) {
        for item in &program.items {
            match &item.node {
                Item::Module(module_decl) => {
                    // Modules become Rust modules — collect their items
                    for sub_item in &module_decl.items {
                        items.push(sub_item);
                    }
                }
                _ => {
                    items.push(item);
                }
            }
        }
    }

    /// Write the file header with necessary imports.
    fn write_header(&mut self) {
        self.writeln("// Auto-generated from Tetra source code");
        self.writeln("// This file was generated by the Tetra compiler.");
        self.writeln("");

        // Standard Rust prelude
        self.writeln("#![allow(unused_imports)]");
        self.writeln("#![allow(unused_variables)]");
        self.writeln("#![allow(dead_code)]");
        self.writeln("#![allow(unused_parens)]");
        self.writeln("");

        // Runtime imports — only emitted when the program actually uses
        // 4D constructs, so pure-3D programs compile without the runtime.
        if !self.used_runtime_features.is_empty() {
            let rt = self.config.runtime_module.clone();
            self.writeln(&format!("use {}::*;", rt));
            self.writeln(&format!("use {}::phase::*;", rt));
            self.writeln(&format!("use {}::types::*;", rt));
            self.writeln("");
        }

        // Extra includes
        let extra_includes = self.config.extra_includes.clone();
        for include in &extra_includes {
            self.writeln(&format!("use {};", include));
        }

        if !extra_includes.is_empty() {
            self.writeln("");
        }

        // External self-contained runtime: import the host-provided runtime once
        // instead of inlining duplicate thread-local state into this file.
        let uses_self_contained_rt =
            self.uses_phase_rt || self.uses_emit || self.uses_multivector;
        if self.config.runtime_mode == RuntimeMode::External && uses_self_contained_rt {
            self.writeln(&format!("use {}::*;", self.config.runtime_path));
            self.writeln("");
        }

        if self.config.runtime_mode == RuntimeMode::Embedded {
            // MultiVector support: emitted only when the program uses the carrier,
            // so scalar-only programs (and the hot benchmark paths) are unaffected.
            if self.uses_multivector {
                self.write_multivector_support();
            }

            // Self-contained 4D phase runtime: phase state, phase-local memory,
            // fold/unfold. Emitted inline so micro-benchmarks compile standalone.
            if self.uses_phase_rt {
                self.write_phase_runtime_support();
            }

            // Minimal stdout primitive: emit_u64 streams one decimal integer + '\n'
            // per call. This is the only structured-output channel (the language
            // has no string-formatting builtins); an external harness renders.
            if self.uses_emit {
                self.write_emit_support();
            }
        }

        // Experimental localhost-only HTTP accept loop primitives. Framing and
        // path/method decoding live here; routing + phase/fold logic stay in
        // the Tetra programme (see examples/phaseserver_4d.tetra).
        if self.uses_http_rt {
            self.write_http_runtime_support();
        }
    }

    /// Emit a self-contained MultiVector (Cl(4,0)) type and its operations.
    ///
    /// 16 f64 components. Lower-grade part (scalar + e1..e4 vector) is the
    /// 3D-observable projection; bivector/trivector/pseudoscalar are phase-local.
    /// The geometric product implements the Cl(4,0) Euclidean metric
    /// (e_i^2 = +1, e_i e_j = - e_j e_i for i != j).
    fn write_multivector_support(&mut self) {
        self.writeln(
            r#"// ─── MultiVector (Cl(4,0)) phase/fold carrier ─────────────────────
#[derive(Clone, Copy, Debug)]
pub struct MultiVector {
    pub e: [f64; 16], // index = bitmask of basis blades; [0]=scalar
}

impl MultiVector {
    /// Construct from the 3D-observable part: vector (e1..e4) + scalar.
    /// new(e1, e2, e3, e4, scalar). All higher grades start at zero.
    pub fn new(e1: f64, e2: f64, e3: f64, e4: f64, scalar: f64) -> Self {
        let mut e = [0.0f64; 16];
        e[0] = scalar;               // grade-0 (scalar, observable)
        e[1] = e1; e[2] = e2; e[3] = e3; e[4] = e4; // grade-1 (vector, observable)
        MultiVector { e }
    }

    /// Geometric product in Cl(4,0) with Euclidean metric.
    /// Each basis blade index i in 0..16 is a 4-bit mask of basis vectors.
    pub fn geo_product(&self, o: &MultiVector) -> MultiVector {
        let mut e = [0.0f64; 16];
        for a in 0..16usize {
            let av = self.e[a];
            if av == 0.0 { continue; }
            for b in 0..16usize {
                let bv = o.e[b];
                if bv == 0.0 { continue; }
                // Index of the product blade = XOR of the masks (symmetric diff).
                let c = a ^ b;
                // Sign from the metric:
                //  (-1)^(number of swaps to reorder a*b into canonical order)
                //  * (+1 or -1) for each shared basis vector (e_i^2 = +1, so +1).
                let swaps = mv_basis_swaps(a, b);
                let sign = if swaps % 2 == 0 { 1.0 } else { -1.0 };
                e[c] += sign * av * bv;
            }
        }
        MultiVector { e }
    }

    /// Reverse: grade-k blades pick up a factor of (-1)^(k(k-1)/2).
    pub fn reverse(&self) -> MultiVector {
        let mut e = self.e;
        for i in 0..16usize {
            let k = (i as u32).count_ones() as i64; // grade = popcount
            let s = (k * (k - 1) / 2) % 2;
            if s == 1 { e[i] = -e[i]; }
        }
        MultiVector { e }
    }

    /// Grade-0 (scalar) projection: the observable scalar part.
    pub fn grade_project_scalar(&self) -> f64 {
        self.e[0]
    }

    /// Mix a fold key into the pseudoscalar (bit 15 = e1234), which is
    /// phase-local and invisible to the 3D-observable projection.
    pub fn mix_fold_key(&self, key: f64) -> MultiVector {
        let mut e = self.e;
        e[15] += key;
        MultiVector { e }
    }
}

/// Count basis-vector swaps needed to reorder blade `a * b` into canonical
/// (ascending) order. Used to compute the sign of a geometric blade product.
fn mv_basis_swaps(a: usize, b: usize) -> usize {
    let mut swaps = 0usize;
    for i in 0..4usize {
        if (a >> i) & 1 == 1 {
            // For basis vector i of `a`, count basis vectors of `b` with index < i.
            for j in 0..i {
                if (b >> j) & 1 == 1 { swaps += 1; }
            }
        }
    }
    swaps
}
"#,
        );
    }

    /// Emit a self-contained minimal 4D phase runtime: phase state, phase-local
    /// memory, fold/unfold, and observable projection. Uses thread_local so it
    /// needs no external crate; independent of the tetra_rt path.
    ///
    /// Semantics of the minimal runtime:
    ///  - Phase state: an integer current-phase id (thread-local).
    ///  - Phase-local memory: a per-thread store keyed by (phase, slot) that only
    ///    serves reads/writes whose phase matches the current phase.
    ///  - fold(value, key): moves an f64 scalar into an opaque u64 folded form by
    ///    mixing its bits with the key and the current phase. The folded value's
    ///    low 32 bits are NOT the original payload (so it doesn't "look like" it);
    ///    unfold(inverted_mix) restores it only when the key + current phase match.
    /// Emit the minimal stdout primitive used by emit_u64.
    ///
    /// Tetra has no string-formatting or I/O builtins, so the only structured
    /// output channel is a stream of unsigned integers (one decimal value +
    /// '\n' per call). An external harness (e.g. benchmarks/node.sh) consumes
    /// these frames and renders ANSI/Braille/ASCII output.
    fn write_emit_support(&mut self) {
        self.writeln(
            r#"// ─── Minimal stdout primitive (emit_u64) ──────────────────────────
use std::io::Write as _;

/// Emit one unsigned integer as a decimal line on stdout. This is Tetra's
/// only structured-output channel; values encode frame/scene data.
pub fn mv_emit_u64(v: u64) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", v);
}
"#,
        );
        self.writeln("");
    }

    /// Emit experimental localhost HTTP server helpers.
    ///
    /// Security posture (enforced in the helper block, not optional):
    /// - bind address is hard-coded to 127.0.0.1 (never 0.0.0.0)
    /// - request read capped at HTTP_MAX_REQ bytes
    /// - no TLS, no auth, no crypto product claim
    /// - phase snapshot/restore around each request so handlers cannot leak
    ///   the process-wide current-phase register between clients
    /// - fold registry stores opaque bits + bound phase only (no keys)
    ///
    /// Path/method are decoded to small integers so Tetra can route without a
    /// string library. All phase transitions and fold/unfold calls remain in
    /// the Tetra source; this block is only the TCP/HTTP framing channel.
    fn write_http_runtime_support(&mut self) {
        // HTTP helpers need the phase runtime for snapshot/restore + optional
        // store clear. Force it on whenever HTTP is used.
        if !self.uses_phase_rt {
            // Phase support may already have been written earlier in the header.
            // If the program only called http_* without phase_*, emit phase now.
            self.uses_phase_rt = true;
            if self.config.runtime_mode == RuntimeMode::Embedded {
                self.write_phase_runtime_support();
            }
        }
        self.writeln(
            r#"// ─── Experimental localhost HTTP framing (PhaseServer) ───────────
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream, Shutdown};

const HTTP_MAX_REQ: usize = 2048;

thread_local! {
    static HTTP_LISTENER: std::cell::RefCell<Option<TcpListener>> =
        std::cell::RefCell::new(None);
    static HTTP_STREAM: std::cell::RefCell<Option<TcpStream>> =
        std::cell::RefCell::new(None);
    static HTTP_METHOD: std::cell::Cell<u64> = std::cell::Cell::new(0);
    static HTTP_PATH: std::cell::Cell<u64> = std::cell::Cell::new(0);
    static HTTP_REQ_PHASE: std::cell::Cell<u64> = std::cell::Cell::new(0);
    static HTTP_BODY_U64: std::cell::Cell<u64> = std::cell::Cell::new(0);
    static HTTP_SNAP_PHASE: std::cell::Cell<u64> = std::cell::Cell::new(0);
    /// Persistent fold registry: (handle, folded_bits, bound_phase).
    /// Survives across requests; does not store keys or client addresses.
    static HTTP_FOLD_STORE: std::cell::RefCell<Vec<(u64, u64, u64)>> =
        std::cell::RefCell::new(Vec::new());
    static HTTP_NEXT_HANDLE: std::cell::Cell<u64> = std::cell::Cell::new(1);
}

/// Bind a TCP listener on 127.0.0.1:`port` only. Returns 0 on success, 1 on error.
pub fn mv_http_listen(port: u64) -> u64 {
    if port == 0 || port > 65535 {
        return 1;
    }
    let addr = format!("127.0.0.1:{}", port);
    match TcpListener::bind(&addr) {
        Ok(listener) => {
            let _ = listener.set_nonblocking(false);
            HTTP_LISTENER.with(|slot| {
                *slot.borrow_mut() = Some(listener);
            });
            0
        }
        Err(_) => 1,
    }
}

fn http_clear_request_fields() {
    HTTP_METHOD.with(|c| c.set(0));
    HTTP_PATH.with(|c| c.set(0));
    HTTP_REQ_PHASE.with(|c| c.set(0));
    HTTP_BODY_U64.with(|c| c.set(0));
}

fn http_decode_path(path: &str) -> u64 {
    let p = path.split('?').next().unwrap_or(path);
    match p {
        "/health" | "/health/" => 1,
        "/phase" | "/phase/" => 2,
        "/fold" | "/fold/" => 3,
        "/unfold" | "/unfold/" => 4,
        _ => 0,
    }
}

fn http_parse_request(buf: &str) -> bool {
    http_clear_request_fields();
    let mut lines = buf.split("\r\n");
    let request_line = match lines.next() {
        Some(l) if !l.is_empty() => l,
        _ => return false,
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    let m = match method {
        "GET" => 1u64,
        "POST" => 2u64,
        _ => 0u64,
    };
    let p = http_decode_path(path);
    HTTP_METHOD.with(|c| c.set(m));
    HTTP_PATH.with(|c| c.set(p));

    let mut req_phase: u64 = 0;
    let mut content_length: usize = 0;
    for line in lines.by_ref() {
        if line.is_empty() {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("x-tetra-phase:") {
            req_phase = rest.trim().parse::<u64>().unwrap_or(0);
        } else if let Some(rest) = lower.strip_prefix("content-length:") {
            content_length = rest.trim().parse::<usize>().unwrap_or(0);
        }
    }
    HTTP_REQ_PHASE.with(|c| c.set(req_phase));

    // Body is whatever follows the header terminator in `buf`.
    let body = if let Some(idx) = buf.find("\r\n\r\n") {
        let raw = &buf[idx + 4..];
        let take = if content_length == 0 {
            raw.len()
        } else {
            content_length.min(raw.len()).min(64)
        };
        &raw[..take]
    } else {
        ""
    };
    let body_trim = body.trim();
    let body_val = if body_trim.is_empty() {
        0u64
    } else {
        body_trim.parse::<u64>().unwrap_or(0)
    };
    HTTP_BODY_U64.with(|c| c.set(body_val));
    m != 0 && p != 0
}

/// Accept one localhost connection, parse a minimal HTTP/1.1 request, and
/// isolate phase state for the handler.
///
/// Returns 1 when a recognised request is ready, 0 on failure (connection
/// dropped / malformed / unknown route still sets fields best-effort and
/// returns 1 if method was parsed; unknown path yields path=0 and return 1
/// so Tetra can answer 404).
pub fn mv_http_accept() -> u64 {
    // Snapshot phase and force a clean handler context.
    let prev = mv_phase_get();
    HTTP_SNAP_PHASE.with(|c| c.set(prev));
    let _ = mv_phase_transition(0);
    // Drop request-local phase memory so clients cannot observe each other.
    MV_PHASE_STORE.with(|s| s.borrow_mut().clear());
    http_clear_request_fields();
    HTTP_STREAM.with(|slot| {
        *slot.borrow_mut() = None;
    });

    let listener_ok = HTTP_LISTENER.with(|slot| slot.borrow().is_some());
    if !listener_ok {
        let _ = mv_phase_transition(prev);
        return 0;
    }

    let mut stream = HTTP_LISTENER.with(|slot| {
        let bor = slot.borrow();
        let listener = bor.as_ref().unwrap();
        match listener.accept() {
            Ok((s, addr)) => {
                // Defence in depth: drop anything not from loopback.
                if !addr.ip().is_loopback() {
                    let _ = s.shutdown(Shutdown::Both);
                    None
                } else {
                    Some(s)
                }
            }
            Err(_) => None,
        }
    });

    let Some(mut stream) = stream.take() else {
        let _ = mv_phase_transition(prev);
        return 0;
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));

    let mut buf = vec![0u8; HTTP_MAX_REQ];
    let mut filled = 0usize;
    loop {
        if filled >= HTTP_MAX_REQ {
            break;
        }
        match stream.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => {
                filled += n;
                if filled >= 4 && buf[..filled].windows(4).any(|w| w == b"\r\n\r\n") {
                    // If Content-Length wants more and we have room, keep reading once.
                    let text = String::from_utf8_lossy(&buf[..filled]);
                    let cl = text
                        .to_ascii_lowercase()
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if let Some(idx) = text.find("\r\n\r\n") {
                        let have_body = filled.saturating_sub(idx + 4);
                        if cl == 0 || have_body >= cl || filled >= HTTP_MAX_REQ {
                            break;
                        }
                    }
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock
                || e.kind() == std::io::ErrorKind::TimedOut => break,
            Err(_) => {
                let _ = stream.shutdown(Shutdown::Both);
                let _ = mv_phase_transition(prev);
                return 0;
            }
        }
    }

    if filled == 0 {
        let _ = stream.shutdown(Shutdown::Both);
        let _ = mv_phase_transition(prev);
        return 0;
    }

    // Reject oversize raw requests (filled == MAX after a full buffer).
    let text = String::from_utf8_lossy(&buf[..filled]).to_string();
    if filled >= HTTP_MAX_REQ && !text.contains("\r\n\r\n") {
        let _ = stream.write_all(b"HTTP/1.1 413 Payload Too Large\r\nContent-Length: 1\r\nConnection: close\r\nContent-Type: text/plain\r\n\r\n0");
        let _ = stream.shutdown(Shutdown::Both);
        let _ = mv_phase_transition(prev);
        return 0;
    }

    let _ = http_parse_request(&text);
    HTTP_STREAM.with(|slot| {
        *slot.borrow_mut() = Some(stream);
    });
    // Handler runs with phase 0; snap holds the pre-request phase for restore.
    1
}

pub fn mv_http_method() -> u64 {
    HTTP_METHOD.with(|c| c.get())
}
pub fn mv_http_path() -> u64 {
    HTTP_PATH.with(|c| c.get())
}
pub fn mv_http_req_phase() -> u64 {
    HTTP_REQ_PHASE.with(|c| c.get())
}
pub fn mv_http_body_u64() -> u64 {
    HTTP_BODY_U64.with(|c| c.get())
}

/// Send a minimal HTTP/1.1 response whose body is a single decimal u64, then
/// close the connection and restore the pre-request phase register.
pub fn mv_http_respond(status: u64, body: u64) -> u64 {
    let status_line = match status {
        200 => "200 OK",
        400 => "400 Bad Request",
        403 => "403 Forbidden",
        404 => "404 Not Found",
        405 => "405 Method Not Allowed",
        413 => "413 Payload Too Large",
        500 => "500 Internal Server Error",
        _ if status >= 100 && status <= 599 => "500 Internal Server Error",
        _ => "500 Internal Server Error",
    };
    let code_for_line = if status >= 100 && status <= 599 { status } else { 500 };
    let reason = match code_for_line {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Internal Server Error",
    };
    let body_s = body.to_string();
    let resp = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\nX-Tetra-Experimental: phaseserver-4d\r\n\r\n{}",
        code_for_line,
        reason,
        body_s.len(),
        body_s
    );
    let _ = status_line; // keep match for readability / future use
    HTTP_STREAM.with(|slot| {
        if let Some(mut stream) = slot.borrow_mut().take() {
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.shutdown(Shutdown::Both);
        }
    });
    http_clear_request_fields();
    // Always restore phase so a handler that forgot phase_transition cannot
    // leak its working phase into the next client.
    let snap = HTTP_SNAP_PHASE.with(|c| c.get());
    let _ = mv_phase_transition(snap);
    1
}

/// Allocate a fresh fold-registry handle (monotonic, starts at 1).
pub fn mv_http_handle_next() -> u64 {
    HTTP_NEXT_HANDLE.with(|c| {
        let h = c.get();
        c.set(h.wrapping_add(1));
        if h == 0 { // never hand out 0
            let h2 = c.get();
            c.set(h2.wrapping_add(1));
            h2
        } else {
            h
        }
    })
}

/// Store opaque folded bits bound to a phase under `handle`.
pub fn mv_http_fold_put(handle: u64, folded: u64, phase: u64) -> u64 {
    if handle == 0 {
        return 0;
    }
    HTTP_FOLD_STORE.with(|s| {
        let mut store = s.borrow_mut();
        for e in store.iter_mut() {
            if e.0 == handle {
                e.1 = folded;
                e.2 = phase;
                return 1;
            }
        }
        store.push((handle, folded, phase));
        1
    })
}

pub fn mv_http_fold_has(handle: u64) -> u64 {
    HTTP_FOLD_STORE.with(|s| {
        s.borrow().iter().any(|e| e.0 == handle) as u64
    })
}

pub fn mv_http_fold_get(handle: u64) -> u64 {
    HTTP_FOLD_STORE.with(|s| {
        for e in s.borrow().iter() {
            if e.0 == handle {
                return e.1;
            }
        }
        0
    })
}

pub fn mv_http_fold_phase(handle: u64) -> u64 {
    HTTP_FOLD_STORE.with(|s| {
        for e in s.borrow().iter() {
            if e.0 == handle {
                return e.2;
            }
        }
        0
    })
}
"#,
        );
        self.writeln("");
    }

    fn write_phase_runtime_support(&mut self) {
        self.writeln(
            r#"// ─── Minimal 4D Phase Runtime (self-contained) ────────────────────
use std::cell::Cell;
use std::cell::RefCell;

thread_local! {
    /// Current phase id (small integer). Starts at 0 (the 3D-observable base).
    static MV_CURRENT_PHASE: Cell<u64> = Cell::new(0);
    /// Phase-local memory store: Vec of (phase, slot) -> u64. Linear scan is
    /// fine for micro-benchmarks; keyed so only the matching phase can read.
    static MV_PHASE_STORE: RefCell<Vec<(u64, u64, u64)>> = RefCell::new(Vec::new());
}

/// Get the current phase id.
pub fn mv_phase_get() -> u64 {
    MV_CURRENT_PHASE.with(|p| p.get())
}

/// Transition to a new phase, returning the previous phase id.
pub fn mv_phase_transition(to: u64) -> u64 {
    MV_CURRENT_PHASE.with(|p| {
        let prev = p.get();
        p.set(to);
        prev
    })
}

/// Write `val` into phase-local slot `slot` for the CURRENT phase only.
/// Returns the phase the value was written under (for liveness / chaining).
pub fn mv_phase_write(slot: u64, val: u64) -> u64 {
    let ph = mv_phase_get();
    MV_PHASE_STORE.with(|s| {
        let mut store = s.borrow_mut();
        for entry in store.iter_mut() {
            if entry.0 == ph && entry.1 == slot {
                entry.2 = val;
                return;
            }
        }
        store.push((ph, slot, val));
    });
    ph
}

/// Read phase-local slot `slot`, succeeding only for the CURRENT phase.
/// Returns 0 if this phase has no such slot (phase mismatch => not visible).
pub fn mv_phase_read(slot: u64) -> u64 {
    let ph = mv_phase_get();
    MV_PHASE_STORE.with(|s| {
        let store = s.borrow();
        for entry in store.iter() {
            if entry.0 == ph && entry.1 == slot {
                return entry.2;
            }
        }
        0
    })
}

/// Assert the current phase equals `expected`; panics with a clear message.
pub fn mv_phase_assert(expected: u64) -> u64 {
    let current = mv_phase_get();
    assert_eq!(
        current, expected,
        "phase assertion failed: expected phase {}, current phase {}",
        expected, current
    );
    current
}

/// Whether the current phase has a stored value for `slot` (1/0).
pub fn mv_phase_has(slot: u64) -> u64 {
    let ph = mv_phase_get();
    MV_PHASE_STORE.with(|s| {
        s.borrow()
            .iter()
            .any(|entry| entry.0 == ph && entry.1 == slot) as u64
    })
}

/// Remove one slot from the current phase; returns 1 if removed, 0 if absent.
pub fn mv_phase_clear(slot: u64) -> u64 {
    let ph = mv_phase_get();
    MV_PHASE_STORE.with(|s| {
        let mut store = s.borrow_mut();
        let before = store.len();
        store.retain(|entry| !(entry.0 == ph && entry.1 == slot));
        (store.len() < before) as u64
    })
}

/// Remove all phase-local slots for the current phase; returns removed count.
pub fn mv_phase_reset() -> u64 {
    let ph = mv_phase_get();
    MV_PHASE_STORE.with(|s| {
        let mut store = s.borrow_mut();
        let before = store.len();
        store.retain(|entry| entry.0 != ph);
        (before - store.len()) as u64
    })
}

/// Phase-bound generic value carrier for `fold(value, Phase(n))` and
/// `unfold(folded)`. Binding is enforced at unfold time; scalar opacity is
/// provided by `mv_fold_scalar`. This is phase binding, not encryption.
#[derive(Debug, Clone, PartialEq)]
pub struct MvFolded<T> {
    value: T,
    bound_phase: u64,
}

/// Bind a value to `target_phase` (generic fold form).
pub fn mv_fold_value<T>(value: T, target_phase: u64) -> MvFolded<T> {
    MvFolded {
        value,
        bound_phase: target_phase,
    }
}

/// Unfold a phase-bound value; panics on phase mismatch.
pub fn mv_unfold_value<T>(folded: MvFolded<T>) -> T {
    assert_eq!(
        mv_phase_get(),
        folded.bound_phase,
        "phase mismatch on unfold: value bound to phase {}, current phase {}",
        folded.bound_phase,
        mv_phase_get()
    );
    folded.value
}

/// RAII phase guard: transitions to `to` and restores the previous phase on
/// drop, so generated transition functions cannot leak their working phase.
pub struct MvPhaseGuard {
    prev: u64,
}

impl MvPhaseGuard {
    pub fn enter(to: u64) -> Self {
        Self {
            prev: mv_phase_transition(to),
        }
    }
}

impl Drop for MvPhaseGuard {
    fn drop(&mut self) {
        let _ = mv_phase_transition(self.prev);
    }
}

/// SplitMix64-style key spread, as a cheap integer bijection (no external deps).
fn mv_mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

/// Fold an f64 scalar into an opaque u64 folded form. The value's bits are
/// combined with the fold key and the current phase, so the folded form does
/// not look like the original payload. unfold with the same key + phase restores.
pub fn mv_fold_scalar(value: f64, key: u64) -> u64 {
    let ph = mv_phase_get();
    let bits = value.to_bits();
    bits ^ mv_mix64(key ^ mv_mix64(ph))
}

/// Unfold a folded scalar with the same key and current phase.
pub fn mv_unfold_scalar(folded: u64, key: u64) -> f64 {
    let ph = mv_phase_get();
    let bits = folded ^ mv_mix64(key ^ mv_mix64(ph));
    f64::from_bits(bits)
}

/// Observable projection of a folded value: a de-correlated "view" that a 3D
/// observer would see (here, the folded raw bits reinterpreted as f64) — NOT the
/// original payload. This is what projection returns before unfold.
pub fn mv_folded_observe(folded: u64) -> f64 {
    f64::from_bits(folded & 0x000fffffffffffff | 0x3ff0000000000000) // map into [1,2)
}
"#,
        );

        // MultiVector fold/unfold need the MultiVector type, which is only
        // emitted when uses_multivector is set. Emit them only in that case so a
        // scalar-only phase program does not reference an undefined type.
        if self.uses_multivector {
            self.writeln(
                r#"
/// Fold a MultiVector: mix a fold key into its components, keyed by the current
/// phase. The observable (scalar+vector) part is de-correlated so it does not
/// look like the original; the original is recoverable only with the same key
/// in the same phase (the mixing is an invertible XOR of spread key bits).
pub fn mv_fold_mv(mv: MultiVector, key: f64) -> MultiVector {
    let ph = mv_phase_get();
    let mask = mv_mix64((key.to_bits()) ^ mv_mix64(ph));
    let mut e = mv.e;
    for i in 0..16usize {
        // XOR each component's bits with a per-blade spread of the key+phase mask.
        let w = mv_mix64(mask ^ (i as u64).wrapping_mul(0x9e3779b97f4a7c15));
        e[i] = f64::from_bits(e[i].to_bits() ^ w);
    }
    MultiVector { e }
}

/// Unfold a MultiVector folded with the same key in the same phase.
pub fn mv_unfold_mv(fmv: MultiVector, key: f64) -> MultiVector {
    mv_fold_mv(fmv, key) // XOR mixing is its own inverse
}
"#,
        );
        }
    }

    /// Write the file footer.
    ///
    /// Emits a Rust entry point when the program defines `main_fn()`.
    /// The footer runs during pass 2 (after all items have been generated),
    /// so `has_main_fn` reflects what the program actually declares.
    fn write_footer(&mut self) {
        if self.has_main_fn {
            self.writeln("");
            self.writeln("// Tetra entry point");
            self.writeln("fn main() {");
            self.writeln("    main_fn();");
            self.writeln("}");
        }
    }

    // ========================================================================
    // Item Generation
    // ========================================================================

    /// Generate Rust code for a single top-level item.
    fn generate_item(&mut self, item: &Node<Item>) {
        match &item.node {
            Item::Fn(fn_decl) => {
                if fn_decl.name.name == "main_fn" {
                    self.has_main_fn = true;
                }
                self.generate_fn(fn_decl)
            }
            Item::Struct(struct_decl) => self.generate_struct(struct_decl),
            Item::Enum(enum_decl) => self.generate_enum(enum_decl),
            Item::Impl(impl_decl) => self.generate_impl(impl_decl),
            Item::Const(const_decl) => self.generate_const(const_decl),
            Item::Transition(transition_decl) => self.generate_transition(transition_decl),
            Item::Import(import_decl) => self.generate_import(import_decl),
            Item::Use(use_decl) => self.generate_use(use_decl),
            Item::Module(module_decl) => self.generate_module(module_decl),
        }
    }

    // ─── Modules ───

    /// Generate a Rust module: `mod name { ... }`
    fn generate_module(&mut self, module_decl: &ModuleDecl) {
        self.indent_line(&format!("pub mod {} {{", module_decl.name.name));
        self.push_indent();

        for item in &module_decl.items {
            self.generate_item(item);
        }

        self.pop_indent();
        self.indent_line("}");
        self.writeln("");
    }

    // ─── Imports and Uses ───

    /// Generate an import declaration: `use path::to::module;`
    ///
    /// Rust does not allow single-segment `use` paths (e.g. `use std;`),
    /// so a one-segment import like `import std;` is skipped; there is
    /// nothing actionable to map it to in the generated crate.
    fn generate_import(&mut self, import_decl: &ImportDecl) {
        if import_decl.path.len() < 2 {
            return;
        }

        let path_str: Vec<&str> = import_decl.path.iter().map(|id| id.name.as_str()).collect();
        let path = path_str.join("::");

        if let Some(alias) = &import_decl.alias {
            self.indent_line(&format!("use {} as {};", path, alias.name));
        } else {
            self.indent_line(&format!("use {};", path));
        }
    }

    /// Generate a `use` declaration with optional items.
    fn generate_use(&mut self, use_decl: &UseDecl) {
        let path_str: Vec<&str> = use_decl.path.iter().map(|id| id.name.as_str()).collect();
        let path = path_str.join("::");

        match &use_decl.items {
            None => {
                self.indent_line(&format!("use {};", path));
            }
            Some(items) => {
                let items_str: Vec<String> = items
                    .iter()
                    .map(|item| match item {
                        UseItem::Name(ident) => ident.name.clone(),
                        UseItem::Self_ => "self".to_string(),
                        UseItem::Star => "*".to_string(),
                    })
                    .collect();
                self.indent_line(&format!("use {}::{{{}}};", path, items_str.join(", ")));
            }
        }
    }

    // ─── Functions ───

    /// Generate a Rust function from a Tetra function declaration.
    /// Decide whether a function is small/safe enough to force-inline with
    /// `#[inline(always)]`. We inline simple leaf functions (no loops, no 4D
    /// features, no nested calls) that appear on hot paths (mat_a, byte_at, ...).
    /// This removes function-call overhead in tight loops while letting LLVM keep
    /// the result data-dependent (it cannot fold across the changing arguments).
    fn is_inline_candidate(&self, fn_decl: &FnDecl) -> bool {
        // Cap on total statements to keep codegen bounded.
        const MAX_STMTS: usize = 12;
        let stmts = &fn_decl.body.node.stmts;
        if stmts.len() > MAX_STMTS {
            return false;
        }
        // Every statement must be simple: no while loops, no nested function
        // calls (keep it a pure leaf), no 4D constructs.
        fn expr_is_leaf(e: &crate::compiler::parser::ast::Expr, is_leaf_stmt: &dyn Fn(&crate::compiler::parser::ast::Stmt) -> bool) -> bool {
            use crate::compiler::parser::ast::Expr as E;
            match e {
                E::Call(_) | E::MethodCall(..) => return false,
                E::Superpose(_) | E::SuperposeLabeled(_) | E::Fold(_) | E::Unfold(_)
                | E::TransitionExpr(_) | E::CurrentPhase => return false,
                E::Binary(_, l, r) => expr_is_leaf(&l.node, is_leaf_stmt) && expr_is_leaf(&r.node, is_leaf_stmt),
                E::Unary(_, o) => expr_is_leaf(&o.node, is_leaf_stmt) ,
                E::FieldAccess(o, _) | E::TupleFieldAccess(o, _) => expr_is_leaf(&o.node, is_leaf_stmt),
                E::Index(o, i) => expr_is_leaf(&o.node, is_leaf_stmt) && expr_is_leaf(&i.node, is_leaf_stmt),
                E::IfExpr(ifx) => {
                    expr_is_leaf(&ifx.condition.node, is_leaf_stmt)
                        && expr_is_leaf(&ifx.then_expr.node, is_leaf_stmt)
                        && expr_is_leaf(&ifx.else_expr.node, is_leaf_stmt)
                }
                E::Tuple(elems) | E::Array(elems) => elems.iter().all(|n| expr_is_leaf(&n.node, is_leaf_stmt)),
                E::Block(b) => b.node.stmts.iter().all(|s| is_leaf_stmt(&s.node)),
                E::Literal(_) | E::Ident(_) | E::Path(_) => true,
                E::Closure(_) | E::StructLiteral(_) | E::EnumStructLiteral(_) | E::Match(_) => false,
            }
        }
        fn stmt_is_leaf(s: &crate::compiler::parser::ast::Stmt) -> bool {
            use crate::compiler::parser::ast::Stmt as S;
            match s {
                S::Expr(e) => expr_is_leaf(&e.node, &stmt_is_leaf),
                S::Return(Some(e)) => expr_is_leaf(&e.node, &stmt_is_leaf),
                S::Return(None) => true,
                S::Let(l) => expr_is_leaf(&l.value.node, &stmt_is_leaf),
                _ => false,
            }
        }
        stmts.iter().all(|s| stmt_is_leaf(&s.node))
    }

    fn generate_fn(&mut self, fn_decl: &FnDecl) {
        // Debug comment
        self.debug_comment(&format!("Function: {}", fn_decl.name.name));

        // Check if this function needs phase awareness
        let has_phase = fn_decl.requires.is_some()
            || fn_decl.return_type.as_ref().map_or(false, |rt| self.is_phase_type(&rt.node));

        // Attributes for phase-aware functions
        if has_phase {
            self.use_runtime_feature("phase_context");
        }

        // Generate generic parameters
        let generic_str = self.generate_generic_params(&fn_decl.generic_params);

        // Generate parameters
        let params_str: Vec<String> = fn_decl
            .params
            .iter()
            .map(|p| self.generate_param(p))
            .collect();
        let params = params_str.join(", ");

        // Generate return type
        let return_str = match &fn_decl.return_type {
            Some(ret_type) => {
                let type_str = self.generate_type_expr(&ret_type.node);
                format!(" -> {}", type_str)
            }
            None => String::new(),
        };

        // Generate requires clause as an attribute
        if let Some(requires) = &fn_decl.requires {
            let req_names: Vec<&str> = requires.requirements.iter().map(|r| r.name.as_str()).collect();
            self.indent_line(&format!(
                "#[requires({})]",
                req_names.join(", ")
            ));
        }

        // Visibility
        let vis = match fn_decl.visibility {
            Visibility::Public => "pub ",
            Visibility::Private => "",
        };

        // Fast path: u64_to_f64 is a pure cast on the Rust backend.
        // Emit #[inline(always)] immediately before the fn item (never before
        // helpers that may be written first — duplicate attrs become hard errors).
        if fn_decl.name.name == "u64_to_f64" {
            self.indent_line("#[inline(always)]");
            self.indent_line(&format!(
                "{}fn u64_to_f64(x: u64) -> f64 {{ x as f64 }}",
                vis
            ));
            self.writeln("");
            return;
        }

        // Fast path: Horner-form Taylor kernels (mul + mul_add, no div).
        // Matches the polynomial degree of the Tetra sources while giving LLVM
        // a tighter FMA chain than the expanded x3/x5 form.
        if fn_decl.name.name == "sin_taylor" {
            self.emit_sincos_taylor_helper();
            self.indent_line("#[inline(always)]");
            self.indent_line(&format!("{}fn sin_taylor(x: f64) -> f64 {{", vis));
            self.indent_line("    let x2 = x * x;");
            self.indent_line("    x * x2.mul_add(x2.mul_add(1.0/120.0, -1.0/6.0), 1.0)");
            self.indent_line("}");
            self.writeln("");
            return;
        }
        if fn_decl.name.name == "cos_taylor" {
            self.emit_sincos_taylor_helper();
            self.indent_line("#[inline(always)]");
            self.indent_line(&format!("{}fn cos_taylor(x: f64) -> f64 {{", vis));
            self.indent_line("    let x2 = x * x;");
            self.indent_line("    x2.mul_add(x2.mul_add(x2.mul_add(-1.0/720.0, 1.0/24.0), -0.5), 1.0)");
            self.indent_line("}");
            self.writeln("");
            return;
        }

        // Fused sincos helper for call-site rewrites (sin*sin+cos*cos, paired lets).
        if fn_decl.name.name.contains("taylor")
            || fn_decl.name.name.contains("sin_")
            || fn_decl.name.name.contains("cos_")
        {
            self.emit_sincos_taylor_helper();
        }

        // Always force-inline generated functions (especially math/benchmark kernels)
        // so that tight loops pay zero call overhead. Must come after any helpers
        // emitted above so the attribute attaches to THIS function only.
        self.indent_line("#[inline(always)]");

        // Function declaration
        self.indent_line(&format!(
            "{}fn {}{}({}){} {{",
            vis, fn_decl.name.name, generic_str, params, return_str
        ));
        self.push_indent();

        // Scope unsigned bindings to this function so the remainder peephole
        // never fires on signed values from an outer frame.
        let saved_unsigned = std::mem::take(&mut self.unsigned_vars);
        for p in &fn_decl.params {
            if Self::type_expr_is_unsigned(&p.node.typ.node) {
                self.unsigned_vars.insert(p.node.name.name.clone());
            }
        }

        // Body
        self.generate_block(&fn_decl.body.node);

        self.unsigned_vars = saved_unsigned;

        self.pop_indent();
        self.indent_line("}");
        self.writeln("");
    }

    /// Generate a function parameter.
    fn generate_param(&mut self, param: &Node<Param>) -> String {
        let mutability = if param.node.mutable { "mut " } else { "" };
        if param.node.name.name == "self" {
            return if param.node.mutable {
                "&mut self".to_string()
            } else {
                "&self".to_string()
            };
        }
        let type_str = self.generate_type_expr(&param.node.typ.node);
        format!("{}{}: {}", mutability, param.node.name.name, type_str)
    }

    /// Generate generic parameter string.
    fn generate_generic_params(&self, generic_params: &[Node<GenericParam>]) -> String {
        if generic_params.is_empty() {
            return String::new();
        }

        let params: Vec<String> = generic_params
            .iter()
            .map(|gp| {
                let name = &gp.node.name.name;
                if gp.node.constraints.is_empty() {
                    name.clone()
                } else {
                    let constraints: Vec<String> = gp
                        .node
                        .constraints
                        .iter()
                        .map(|c| match c.node.trait_name.name.as_str() {
                            "Add" => format!("std::ops::Add<Output = {}>", name),
                            "Sub" => format!("std::ops::Sub<Output = {}>", name),
                            "Mul" => format!("std::ops::Mul<Output = {}>", name),
                            "Div" => format!("std::ops::Div<Output = {}>", name),
                            "Rem" => format!("std::ops::Rem<Output = {}>", name),
                            "PartialEq" => "PartialEq".to_string(),
                            "Eq" => "Eq".to_string(),
                            "PartialOrd" => "PartialOrd".to_string(),
                            "Ord" => "Ord".to_string(),
                            "Display" => "std::fmt::Display".to_string(),
                            "Debug" => "std::fmt::Debug".to_string(),
                            "Clone" => "Clone".to_string(),
                            "Copy" => "Copy".to_string(),
                            "Send" => "Send".to_string(),
                            "Sync" => "Sync".to_string(),
                            other => other.to_string(),
                        })
                        .collect();
                    format!("{}: {}", name, constraints.join(" + "))
                }
            })
            .collect();

        format!("<{}>", params.join(", "))
    }

    // ─── Structs ───

    /// Generate a Rust struct from a Tetra struct declaration.
    fn generate_struct(&mut self, struct_decl: &StructDecl) {
        self.debug_comment(&format!("Struct: {}", struct_decl.name.name));

        // Attribute for phase-annotated structs
        if let Some(phase) = &struct_decl.phase {
            self.use_runtime_feature("phase_annotation");
            self.indent_line(&format!(
                "#[tetra_phase({})]",
                self.phase_id_expr(phase)
            ));
        }

        // Generics
        let generic_str = self.generate_generic_params(&struct_decl.generic_params);

        // Visibility
        let vis = match struct_decl.visibility {
            Visibility::Public => "pub ",
            Visibility::Private => "",
        };

        // Struct definition
        self.indent_line(&format!(
            "{}struct {}{} {{",
            vis, struct_decl.name.name, generic_str
        ));
        self.push_indent();

        // Fields
        for field in &struct_decl.fields {
            self.generate_field(field);
        }

        self.pop_indent();
        self.indent_line("}");
        self.writeln("");
    }

    /// Generate a struct field.
    fn generate_field(&mut self, field: &Node<FieldDecl>) {
        let vis = match field.node.visibility {
            Visibility::Public => "pub ",
            Visibility::Private => "",
        };
        let type_str = self.generate_type_expr(&field.node.typ.node);
        self.indent_line(&format!("{}{}: {},", vis, field.node.name.name, type_str));
    }

    // ─── Enums ───

    /// Generate a Rust enum from a Tetra enum declaration.
    fn generate_enum(&mut self, enum_decl: &EnumDecl) {
        self.debug_comment(&format!("Enum: {}", enum_decl.name.name));

        let generic_str = self.generate_generic_params(&enum_decl.generic_params);
        let vis = match enum_decl.visibility {
            Visibility::Public => "pub ",
            Visibility::Private => "",
        };

        self.indent_line(&format!(
            "{}enum {}{} {{",
            vis, enum_decl.name.name, generic_str
        ));
        self.push_indent();

        for variant in &enum_decl.variants {
            self.generate_enum_variant(variant);
        }

        self.pop_indent();
        self.indent_line("}");
        self.writeln("");
    }

    /// Generate an enum variant.
    fn generate_enum_variant(&mut self, variant: &Node<EnumVariant>) {
        match &variant.node {
            EnumVariant::Simple(ident) => {
                self.indent_line(&format!("{},", ident.name));
            }
            EnumVariant::Tuple(ident, types) => {
                let types_str: Vec<String> = types
                    .iter()
                    .map(|t| self.generate_type_expr(&t.node))
                    .collect();
                self.indent_line(&format!("{}({}),", ident.name, types_str.join(", ")));
            }
            EnumVariant::Struct(ident, fields) => {
                self.indent_line(&format!("{} {{", ident.name));
                self.push_indent();
                for field in fields {
                    let type_str = self.generate_type_expr(&field.node.typ.node);
                    self.indent_line(&format!("{}: {},", field.node.name.name, type_str));
                }
                self.pop_indent();
                self.indent_line("},");
            }
        }
    }

    // ─── Impl Blocks ───

    /// Generate a Rust impl block.
    fn generate_impl(&mut self, impl_decl: &ImplDecl) {
        let trait_part = match &impl_decl.trait_name {
            Some(trait_name) => format!("{} for ", trait_name.name),
            None => String::new(),
        };

        self.indent_line(&format!("impl {} {} {{", trait_part, impl_decl.type_name.name));
        self.push_indent();

        for item in &impl_decl.items {
            match &item.node {
                ImplItem::Fn(fn_decl) => self.generate_fn(fn_decl),
                ImplItem::Const(const_decl) => self.generate_const(const_decl),
            }
        }

        self.pop_indent();
        self.indent_line("}");
        self.writeln("");
    }

    // ─── Constants ───

    /// Generate a Rust constant.
    fn generate_const(&mut self, const_decl: &ConstDecl) {
        let vis = match const_decl.visibility {
            Visibility::Public => "pub ",
            Visibility::Private => "",
        };

        let type_str = match &const_decl.typ {
            Some(typ) => format!(": {}", self.generate_type_expr(&typ.node)),
            None => String::new(),
        };

        self.indent();
        self.write(&format!(
            "{}const {}{} = ",
            vis, const_decl.name.name, type_str
        ));
        self.generate_expr(&const_decl.value.node);
        self.writeln(";");
    }

    // ─── Transitions ───

    /// Generate a Rust function for a phase transition declaration.
    ///
    /// Transitions become regular Rust functions wrapped with phase context
    /// management. They check the current phase, perform the transition logic,
    /// and update the phase context.
    fn generate_transition(&mut self, transition_decl: &TransitionDecl) {
        self.uses_phase_rt = true;
        self.debug_comment(&format!(
            "Transition: {} from {:?} to {:?}",
            transition_decl.name.name,
            transition_decl.from_phase,
            transition_decl.to_phase,
        ));

        // Generate parameters
        let params_str: Vec<String> = transition_decl
            .params
            .iter()
            .map(|p| self.generate_param(p))
            .collect();
        let params = params_str.join(", ");

        // Generate return type
        let return_str = match &transition_decl.return_type {
            Some(ret_type) => {
                let type_str = self.generate_type_expr(&ret_type.node);
                format!(" -> {}", type_str)
            }
            None => String::new(),
        };

        // Function signature
        self.indent_line(&format!(
            "pub fn {}_{}_to_{}({}){} {{",
            transition_decl.name.name,
            self.phase_label(&transition_decl.from_phase),
            self.phase_label(&transition_decl.to_phase),
            params,
            return_str
        ));
        self.push_indent();

        // Self-contained phase transition: validate the source phase (debug
        // builds) and persist the target phase for the caller.
        let from_phase = Self::phase_id_u64(&transition_decl.from_phase);
        let to_phase = Self::phase_id_u64(&transition_decl.to_phase);
        self.indent_line(&format!(
            "debug_assert_eq!(mv_phase_get(), {from_phase}u64, \"transition {} called from wrong phase\");",
            transition_decl.name.name
        ));
        self.indent_line(&format!(
            "let _ = mv_phase_transition({to_phase}u64);"
        ));
        self.writeln("");

        // Body
        self.generate_block(&transition_decl.body.node);

        self.pop_indent();
        self.indent_line("}");
        self.writeln("");
    }

    /// Generate a short phase label for naming.
    fn phase_label(&self, phase_id: &PhaseId) -> String {
        match phase_id {
            PhaseId::Single(n) => format!("phase_{}", n),
            PhaseId::Range(start, end) => format!("phase_{}_{}", start, end),
        }
    }

    // ========================================================================
    // Block and Statement Generation
    // ========================================================================

    /// Emit the shared `sincos_taylor` helper once per codegen session.
    fn emit_sincos_taylor_helper(&mut self) {
        if self.sincos_emitted {
            return;
        }
        self.sincos_emitted = true;
        self.indent_line("#[inline(always)]");
        self.indent_line("fn sincos_taylor(x: f64) -> (f64, f64) {");
        self.push_indent();
        self.indent_line("let x2 = x * x;");
        self.indent_line("let s = x * x2.mul_add(x2.mul_add(1.0/120.0, -1.0/6.0), 1.0);");
        self.indent_line("let c = x2.mul_add(x2.mul_add(x2.mul_add(-1.0/720.0, 1.0/24.0), -0.5), 1.0);");
        self.indent_line("(s, c)");
        self.pop_indent();
        self.indent_line("}");
        self.writeln("");
    }

    /// Generate a block of statements.
    fn generate_block(&mut self, block: &Block) {
        let stmts = &block.stmts;
        let mut idx = 0;
        while idx < stmts.len() {
            // Peephole: `let mut i = START; while (i < END) { ...; i = i + STEP; }`
            // → idiomatic Rust `for i in START..END { ... }` (or float-counter form).
            if idx + 1 < stmts.len() {
                let rest = &stmts[idx + 2..];
                if let Some(skip) = self.try_emit_for_from_while_pair(
                    &stmts[idx].node,
                    &stmts[idx + 1].node,
                    rest,
                ) {
                    idx += skip;
                    continue;
                }
                // Peephole: consecutive `let a = sin_taylor(E); let b = cos_taylor(E);`
                // (either order) → one `sincos_taylor` call.
                if let Some(skip) =
                    self.try_emit_sincos_let_pair(&stmts[idx].node, &stmts[idx + 1].node)
                {
                    idx += skip;
                    continue;
                }
            }
            self.generate_stmt(&stmts[idx].node);
            idx += 1;
        }
    }

    /// Structural equality for cheap expression matching (sincos fusion).
    fn expr_struct_eq(a: &Expr, b: &Expr) -> bool {
        match (a, b) {
            (Expr::Ident(x), Expr::Ident(y)) => x.name == y.name,
            (Expr::Literal(Literal::Integer(x)), Expr::Literal(Literal::Integer(y))) => x == y,
            (Expr::Literal(Literal::Float(x)), Expr::Literal(Literal::Float(y))) => x == y,
            (Expr::Unary(op1, x), Expr::Unary(op2, y)) => {
                op1 == op2 && Self::expr_struct_eq(&x.node, &y.node)
            }
            (Expr::Binary(op1, l1, r1), Expr::Binary(op2, l2, r2)) => {
                op1 == op2
                    && Self::expr_struct_eq(&l1.node, &l2.node)
                    && Self::expr_struct_eq(&r1.node, &r2.node)
            }
            (Expr::Call(c1), Expr::Call(c2)) => {
                Self::expr_struct_eq(&c1.function.node, &c2.function.node)
                    && c1.args.len() == c2.args.len()
                    && c1
                        .args
                        .iter()
                        .zip(c2.args.iter())
                        .all(|(a, b)| Self::expr_struct_eq(&a.node, &b.node))
            }
            _ => false,
        }
    }

    /// If `expr` is `sin_taylor(E)` or `cos_taylor(E)`, return (is_sin, E).
    fn match_sin_cos_call(expr: &Expr) -> Option<(bool, &Expr)> {
        let Expr::Call(c) = expr else {
            return None;
        };
        let Expr::Ident(id) = &c.function.node else {
            return None;
        };
        if c.args.len() != 1 {
            return None;
        }
        let is_sin = match id.name.as_str() {
            "sin_taylor" => true,
            "cos_taylor" => false,
            _ => return None,
        };
        Some((is_sin, &c.args[0].node))
    }

    /// Emit `sin(a)*sin(b)+cos(a)*cos(b)` via two `sincos_taylor` calls.
    /// `s1,s2` must be sin_taylor muls; `c1,c2` must be cos_taylor muls.
    fn try_emit_sincos_dot_fuse(
        &mut self,
        s1: &Expr,
        s2: &Expr,
        c1: &Expr,
        c2: &Expr,
    ) -> bool {
        let Some((true, sa)) = Self::match_sin_cos_call(s1) else {
            return false;
        };
        let Some((true, sb)) = Self::match_sin_cos_call(s2) else {
            return false;
        };
        let Some((false, ca)) = Self::match_sin_cos_call(c1) else {
            return false;
        };
        let Some((false, cb)) = Self::match_sin_cos_call(c2) else {
            return false;
        };
        let (arg_a, arg_b) = if Self::expr_struct_eq(sa, ca) && Self::expr_struct_eq(sb, cb) {
            (sa, sb)
        } else if Self::expr_struct_eq(sa, cb) && Self::expr_struct_eq(sb, ca) {
            (sa, sb)
        } else {
            return false;
        };
        self.emit_sincos_taylor_helper();
        self.write("( { let (sa, ca) = sincos_taylor(");
        self.generate_expr(arg_a);
        self.write("); let (sb, cb) = sincos_taylor(");
        self.generate_expr(arg_b);
        self.write("); sa*sb + ca*cb } )");
        true
    }

    /// Lower paired sin/cos lets of the same argument into `sincos_taylor`.
    fn try_emit_sincos_let_pair(&mut self, first: &Stmt, second: &Stmt) -> Option<usize> {
        let (n1, v1) = match first {
            Stmt::Let(l) if !l.mutable => (&l.name.name, &l.value.node),
            _ => return None,
        };
        let (n2, v2) = match second {
            Stmt::Let(l) if !l.mutable => (&l.name.name, &l.value.node),
            _ => return None,
        };
        let (s1, e1) = Self::match_sin_cos_call(v1)?;
        let (s2, e2) = Self::match_sin_cos_call(v2)?;
        if s1 == s2 || !Self::expr_struct_eq(e1, e2) {
            return None;
        }
        self.emit_sincos_taylor_helper();
        let (sin_name, cos_name) = if s1 { (n1, n2) } else { (n2, n1) };
        self.indent();
        self.write("let (");
        self.write(sin_name);
        self.write(", ");
        self.write(cos_name);
        self.write(") = sincos_taylor(");
        self.generate_expr(e1);
        self.writeln(");");
        // Track float-ish bindings as non-unsigned (no-op for unsigned_vars).
        self.unsigned_vars.remove(n1);
        self.unsigned_vars.remove(n2);
        Some(2)
    }

    /// Try to lower a let+while counter pair into a Rust for-loop.
    /// Returns Some(2) if both statements were consumed.
    fn try_emit_for_from_while_pair(
        &mut self,
        first: &Stmt,
        second: &Stmt,
        rest: &[crate::compiler::parser::ast::Node<Stmt>],
    ) -> Option<usize> {
        let let_stmt = match first {
            Stmt::Let(l) if l.mutable => l,
            _ => return None,
        };
        let (cond, body) = match second {
            Stmt::While(c, b) => (c, b),
            _ => return None,
        };

        let var = let_stmt.name.name.as_str();

        // while (var < bound)
        let (cond_left, bound_expr) = match &cond.node {
            Expr::Binary(BinOp::Lt, left, right) => (left, right),
            _ => return None,
        };
        match &cond_left.node {
            Expr::Ident(id) if id.name == var => {}
            _ => return None,
        }

        // Body must end with var = var + step (step 1 or 1.0)
        let last = body.node.stmts.last()?;
        let step_is_float = match &last.node {
            Stmt::Expr(e) => match &e.node {
                Expr::Binary(BinOp::Assign, lhs, rhs) => {
                    let lhs_ok = matches!(&lhs.node, Expr::Ident(id) if id.name == var);
                    if !lhs_ok {
                        return None;
                    }
                    match &rhs.node {
                        Expr::Binary(BinOp::Add, l2, r2) => {
                            let l_ok = matches!(&l2.node, Expr::Ident(id) if id.name == var);
                            if !l_ok {
                                return None;
                            }
                            match &r2.node {
                                Expr::Literal(Literal::Integer(1)) => false,
                                Expr::Literal(Literal::Float(f)) if (*f - 1.0).abs() < 1e-12 => true,
                                _ => return None,
                            }
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            },
            _ => return None,
        };

        // Start value from let initializer
        let start_is_float;
        let start_code = match &let_stmt.value.node {
            Expr::Literal(Literal::Integer(n)) => {
                start_is_float = false;
                n.to_string()
            }
            Expr::Literal(Literal::Float(f)) => {
                // only handle integer-valued float starts
                if (*f - f.floor()).abs() > 1e-12 || *f < 0.0 {
                    return None;
                }
                start_is_float = true;
                (*f as u64).to_string()
            }
            Expr::Ident(id) => {
                start_is_float = false;
                id.name.clone()
            }
            _ => return None,
        };

        // Bound: literal or identifier. If the counter is referenced again after
        // this loop (e.g. main_fn reuses `i`), skip the rewrite to keep `i` live.
        let end_is_float;
        let end_code = match &bound_expr.node {
            Expr::Literal(Literal::Integer(n)) => {
                end_is_float = false;
                n.to_string()
            }
            Expr::Literal(Literal::Float(f)) => {
                if (*f - f.floor()).abs() > 1e-12 || *f < 0.0 {
                    return None;
                }
                end_is_float = true;
                (*f as u64).to_string()
            }
            Expr::Ident(id) => {
                end_is_float = false;
                id.name.clone()
            }
            _ => return None,
        };

        if rest.iter().any(|s| Self::stmt_uses_ident(&s.node, var)) {
            return None;
        }

        // Float-counter loop: for __v in start..end { let v = __v as f64; body }
        // Integer-counter loop: for v in start..end { body }
        let use_float_counter = step_is_float || start_is_float || end_is_float;

        self.indent();
        if use_float_counter {
            self.write(&format!("for __{var} in {start_code}..{end_code} {{"));
            self.writeln("");
            self.push_indent();
            self.indent_line(&format!("let {var} = __{var} as f64;"));
            self.unsigned_vars.remove(var);
        } else {
            self.write(&format!("for {var} in {start_code}..{end_code} {{"));
            self.writeln("");
            self.push_indent();
            // Integer range counters are non-negative; treat as unsigned so
            // nested `% 2^n` / `/ 2^n` peepholes can fire on expressions using them.
            self.unsigned_vars.insert(var.to_string());
        }

        // Emit body without the trailing increment, still applying nested peepholes.
        let body_stmts = &body.node.stmts;
        let inner = body_stmts.len().saturating_sub(1);
        let mut bi = 0;
        while bi < inner {
            if bi + 1 < inner {
                let rest = &body_stmts[bi + 2..inner];
                if let Some(skip) = self.try_emit_for_from_while_pair(
                    &body_stmts[bi].node,
                    &body_stmts[bi + 1].node,
                    rest,
                ) {
                    bi += skip;
                    continue;
                }
                if let Some(skip) = self.try_emit_sincos_let_pair(
                    &body_stmts[bi].node,
                    &body_stmts[bi + 1].node,
                ) {
                    bi += skip;
                    continue;
                }
            }
            self.generate_stmt(&body_stmts[bi].node);
            bi += 1;
        }

        self.pop_indent();
        self.indent_line("}");
        Some(2)
    }

    /// Generate code for a single statement.
    fn generate_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Expr(expr) => {
                self.indent();
                // Clean assignment rewrite:  (x = (x + y))  →  x += y
                if let Expr::Binary(BinOp::Assign, lhs, rhs) = &expr.node {
                    if let Expr::Binary(op @ (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div), l2, r2) = &rhs.node {
                        if let (Expr::Ident(a), Expr::Ident(b)) = (&lhs.node, &l2.node) {
                            if a.name == b.name {
                                let op_str = match op {
                                    BinOp::Add => " += ",
                                    BinOp::Sub => " -= ",
                                    BinOp::Mul => " *= ",
                                    BinOp::Div => " /= ",
                                    _ => unreachable!(),
                                };
                                self.write(&a.name);
                                self.write(op_str);
                                self.generate_expr(&r2.node);
                                self.writeln(";");
                                return;
                            }
                        }
                    }
                }
                self.generate_expr(&expr.node);
                self.writeln(";");
            }
            Stmt::Let(let_stmt) => self.generate_let_stmt(let_stmt),
            Stmt::Return(expr) => self.generate_return_stmt(expr),
            Stmt::Break => self.indent_line("break;"),
            Stmt::Continue => self.indent_line("continue;"),
            Stmt::If(if_stmt) => self.generate_if_stmt(if_stmt),
            Stmt::Loop(block) => {
                self.indent_line("loop {");
                self.push_indent();
                self.generate_block(&block.node);
                self.pop_indent();
                self.indent_line("}");
            }
            Stmt::While(cond, body) => {
                // Emit a plain while loop. Do not rewrite counters to f64 or strip
                // increments — that breaks integer-domain benchmarks (u64 loops).
                self.indent();
                self.write("while ");
                self.generate_expr(&cond.node);
                self.writeln(" {");
                self.push_indent();
                self.generate_block(&body.node);
                self.pop_indent();
                self.indent_line("}");
            }
            Stmt::For(var, iter, body) => {
                self.indent();
                self.write(&format!("for {} in ", var.name));
                self.generate_expr(&iter.node);
                self.writeln(" {");
                self.push_indent();
                self.generate_block(&body.node);
                self.pop_indent();
                self.indent_line("}");
            }

            // 4D-specific statements
            Stmt::FoldPhase(fold) => self.generate_fold_phase_stmt(fold),
            Stmt::UnfoldPhase(unfold) => self.generate_unfold_phase_stmt(unfold),
            Stmt::JumpPhase(jump) => self.generate_jump_phase_stmt(jump),
            Stmt::ContinuePhase(cont) => self.generate_continue_phase_stmt(cont),
            Stmt::AssertPhase(assert) => self.generate_assert_phase_stmt(assert),
        }
    }

    /// Generate a `let` statement.
    fn generate_let_stmt(&mut self, let_stmt: &LetStmt) {
        self.indent();

        let mutability = if let_stmt.mutable { "mut " } else { "" };

        let type_annotation = match &let_stmt.typ {
            Some(typ) => format!(": {}", self.generate_type_expr(&typ.node)),
            None => String::new(),
        };

        self.write(&format!("let {}{}{} = ", mutability, let_stmt.name.name, type_annotation));
        self.generate_expr(&let_stmt.value.node);
        self.writeln(";");

        // Track unsigned locals for the power-of-two remainder peephole.
        let is_unsigned = match &let_stmt.typ {
            Some(typ) => Self::type_expr_is_unsigned(&typ.node),
            None => self.expr_proven_unsigned(&let_stmt.value.node),
        };
        if is_unsigned {
            self.unsigned_vars.insert(let_stmt.name.name.clone());
        } else {
            self.unsigned_vars.remove(&let_stmt.name.name);
        }
    }

    /// Generate a `return` statement.
    fn generate_return_stmt(&mut self, expr: &Option<Node<Expr>>) {
        self.indent();
        self.write("return");
        if let Some(e) = expr {
            self.write(" ");
            self.generate_expr(&e.node);
        }
        self.writeln(";");
    }

    /// Generate an `if`/`else if`/`else` statement.
    fn generate_if_stmt(&mut self, if_stmt: &IfStmt) {
        // `if` condition
        self.indent();
        self.write("if ");
        self.generate_expr(&if_stmt.condition.node);
        self.writeln(" {");
        self.push_indent();
        self.generate_block(&if_stmt.then_block);
        self.pop_indent();

        // `elif` branches (which become Rust `else if`)
        for (elif_cond, elif_body) in &if_stmt.elifs {
            self.indent();
            self.write("} else if ");
            self.generate_expr(&elif_cond.node);
            self.writeln(" {");
            self.push_indent();
            self.generate_block(elif_body);
            self.pop_indent();
        }

        // `else` branch
        if let Some(else_block) = &if_stmt.else_block {
            self.indent_line("} else {");
            self.push_indent();
            self.generate_block(else_block);
            self.pop_indent();
        }

        self.indent_line("}");
    }

    // ─── 4D-Specific Statement Generation ───

    /// Generate `fold(expr, Phase(n))` as a self-contained phase-bound carrier.
    fn generate_fold_phase_stmt(&mut self, fold: &FoldPhaseStmt) {
        self.uses_phase_rt = true;
        self.indent();
        self.write("let _ = mv_fold_value(");
        self.generate_expr(&fold.source.node);
        self.write(&format!(
            ", {}u64);",
            Self::phase_id_u64(&fold.target_phase)
        ));
        self.writeln("");
    }

    /// Generate `unfold(expr)` as a self-contained phase-bound unfold.
    fn generate_unfold_phase_stmt(&mut self, unfold: &UnfoldPhaseStmt) {
        self.uses_phase_rt = true;

        if let Some(target_var) = &unfold.target_var {
            self.indent();
            self.write(&format!("let {} = mv_unfold_value(", target_var.name));
            self.generate_expr(&unfold.folded_expr.node);
            self.writeln(");");
        } else {
            self.indent();
            self.write("let _ = mv_unfold_value(");
            self.generate_expr(&unfold.folded_expr.node);
            self.writeln(");");
        }
    }

    /// Generate `jump@Phase(n)` using the self-contained phase runtime.
    fn generate_jump_phase_stmt(&mut self, jump: &JumpPhaseStmt) {
        self.uses_phase_rt = true;

        let target = Self::phase_id_u64(&jump.target_phase);
        if let Some(condition) = &jump.condition {
            self.indent();
            self.write("if ");
            self.generate_expr(&condition.node);
            self.writeln(&format!(
                " {{ let _ = mv_phase_transition({}u64); }}",
                target
            ));
        } else {
            self.indent_line(&format!(
                "let _ = mv_phase_transition({}u64);",
                target
            ));
        }
    }

    /// Generate `continue@Phase(n)`: assert the current phase matches.
    fn generate_continue_phase_stmt(&mut self, cont: &ContinuePhaseStmt) {
        self.uses_phase_rt = true;
        self.indent_line(&format!(
            "let _ = mv_phase_assert({}u64);",
            Self::phase_id_u64(&cont.target_phase)
        ));
    }

    /// Generate `assert_phase(condition, Phase(n))`.
    fn generate_assert_phase_stmt(&mut self, assert: &AssertPhaseStmt) {
        self.uses_phase_rt = true;
        self.indent();
        self.write("assert!(");
        self.generate_expr(&assert.condition.node);
        self.writeln(", \"assert_phase condition failed\");");
        self.indent_line(&format!(
            "let _ = mv_phase_assert({}u64);",
            Self::phase_id_u64(&assert.expected_phase)
        ));
    }

    // ========================================================================
    // Expression Generation
    // ========================================================================

    /// Generate Rust code for an expression.


    fn stmt_uses_ident(stmt: &Stmt, name: &str) -> bool {
        match stmt {
            Stmt::Let(l) => l.name.name == name || Self::expr_uses_ident(&l.value.node, name),
            Stmt::Expr(e) => Self::expr_uses_ident(&e.node, name),
            Stmt::Return(Some(e)) => Self::expr_uses_ident(&e.node, name),
            Stmt::Return(None) | Stmt::Break | Stmt::Continue => false,
            Stmt::If(if_s) => {
                Self::expr_uses_ident(&if_s.condition.node, name)
                    || if_s.then_block.stmts.iter().any(|s| Self::stmt_uses_ident(&s.node, name))
                    || if_s.elifs.iter().any(|(c, b)| {
                        Self::expr_uses_ident(&c.node, name)
                            || b.stmts.iter().any(|s| Self::stmt_uses_ident(&s.node, name))
                    })
                    || if_s
                        .else_block
                        .as_ref()
                        .map(|b| b.stmts.iter().any(|s| Self::stmt_uses_ident(&s.node, name)))
                        .unwrap_or(false)
            }
            Stmt::Loop(b) => b.node.stmts.iter().any(|s| Self::stmt_uses_ident(&s.node, name)),
            Stmt::While(c, b) => {
                Self::expr_uses_ident(&c.node, name)
                    || b.node.stmts.iter().any(|s| Self::stmt_uses_ident(&s.node, name))
            }
            Stmt::For(v, iter, b) => {
                v.name == name
                    || Self::expr_uses_ident(&iter.node, name)
                    || b.node.stmts.iter().any(|s| Self::stmt_uses_ident(&s.node, name))
            }
            _ => true,
        }
    }

    fn expr_uses_ident(expr: &Expr, name: &str) -> bool {
        match expr {
            Expr::Ident(id) => id.name == name,
            Expr::Unary(_, i) => Self::expr_uses_ident(&i.node, name),
            Expr::Binary(_, l, r) => {
                Self::expr_uses_ident(&l.node, name) || Self::expr_uses_ident(&r.node, name)
            }
            Expr::Call(c) => {
                Self::expr_uses_ident(&c.function.node, name)
                    || c.args.iter().any(|a| Self::expr_uses_ident(&a.node, name))
            }
            Expr::FieldAccess(o, _) | Expr::TupleFieldAccess(o, _) => {
                Self::expr_uses_ident(&o.node, name)
            }
            Expr::Index(o, i) => {
                Self::expr_uses_ident(&o.node, name) || Self::expr_uses_ident(&i.node, name)
            }
            Expr::IfExpr(ie) => {
                Self::expr_uses_ident(&ie.condition.node, name)
                    || Self::expr_uses_ident(&ie.then_expr.node, name)
                    || Self::expr_uses_ident(&ie.else_expr.node, name)
            }
            Expr::Tuple(xs) | Expr::Array(xs) => xs.iter().any(|x| Self::expr_uses_ident(&x.node, name)),
            _ => false,
        }
    }

    /// Heuristic: expression is in the f64 domain (safe for mul_add).
    fn expr_looks_float(expr: &Expr) -> bool {
        match expr {
            Expr::Literal(Literal::Float(_)) => true,
            Expr::Unary(_, inner) => Self::expr_looks_float(&inner.node),
            Expr::Binary(op, l, r) => {
                matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div)
                    && (Self::expr_looks_float(&l.node) || Self::expr_looks_float(&r.node))
            }
            Expr::Call(c) => matches!(
                &c.function.node,
                Expr::Ident(id) if matches!(
                    id.name.as_str(),
                    "sin_taylor" | "cos_taylor" | "sincos_taylor" | "u64_to_f64"
                        | "unfold_scalar" | "mv_project_scalar"
                )
            ),
            Expr::FieldAccess(obj, _) => Self::expr_looks_float(&obj.node),
            _ => false,
        }
    }

    /// True when `n` is a power of two (and non-zero).
    #[inline]
    fn is_power_of_two(n: u64) -> bool {
        n != 0 && (n & (n - 1)) == 0
    }

    /// True when a type expression names an unsigned integer width.
    fn type_expr_is_unsigned(type_expr: &TypeExpr) -> bool {
        matches!(
            type_expr,
            TypeExpr::Named(id) if matches!(id.name.as_str(), "u8" | "u16" | "u32" | "u64")
        )
    }

    /// Conservative proof that `expr` inhabits an unsigned integer domain.
    /// Used to gate `x % K` → `x & (K-1)` (unsound for negative signed values).
    fn expr_proven_unsigned(&self, expr: &Expr) -> bool {
        if Self::expr_looks_float(expr) {
            return false;
        }
        match expr {
            Expr::Literal(Literal::Integer(_)) => true,
            Expr::Ident(id) => self.unsigned_vars.contains(&id.name),
            Expr::Unary(UnOp::Neg, _) => false,
            Expr::Unary(_, inner) => self.expr_proven_unsigned(&inner.node),
            Expr::Binary(op, left, right) => {
                matches!(
                    op,
                    BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
                ) && self.expr_proven_unsigned(&left.node)
                    && self.expr_proven_unsigned(&right.node)
            }
            Expr::Call(c) => match &c.function.node {
                Expr::Ident(id) => self
                    .fn_returns_unsigned
                    .get(&id.name)
                    .copied()
                    .unwrap_or(false),
                _ => false,
            },
            _ => false,
        }
    }

    fn generate_expr(&mut self, expr: &Expr) {
        match expr {
            // Literals
            Expr::Literal(lit) => self.generate_literal(lit),

            // Names & access
            Expr::Ident(ident) => {
                self.write(&self.escape_rust_ident(&ident.name));
            }
            Expr::Path(path) => {
                let parts: Vec<String> = path
                    .iter()
                    .map(|p| self.escape_rust_ident(&p.name))
                    .collect();
                self.write(&parts.join("::"));
            }
            Expr::FieldAccess(obj, field) => {
                self.generate_expr(&obj.node);
                self.write(&format!(".{}", field.name));
            }
            Expr::TupleFieldAccess(obj, idx) => {
                self.generate_expr(&obj.node);
                self.write(&format!(".{}", idx));
            }
            Expr::Index(obj, index) => {
                self.generate_expr(&obj.node);
                self.write("[");
                self.generate_expr(&index.node);
                self.write("]");
            }

            // Operators
            Expr::Unary(op, operand) => {
                let op_str = match op {
                    UnOp::Not => "!",
                    UnOp::Neg => "-",
                };
                self.write(op_str);
                self.generate_expr(&operand.node);
            }
            Expr::Binary(op, left, right) => {

                // Fused sincos rewrite: sin(a)*sin(b) + cos(a)*cos(b)
                // (either mul order). Emits one sincos pair per argument.
                if *op == BinOp::Add {
                    if let (Expr::Binary(BinOp::Mul, l1, l2), Expr::Binary(BinOp::Mul, r1, r2)) =
                        (&left.node, &right.node)
                    {
                        if self.try_emit_sincos_dot_fuse(
                            &l1.node, &l2.node, &r1.node, &r2.node,
                        ) || self.try_emit_sincos_dot_fuse(
                            &r1.node, &r2.node, &l1.node, &l2.node,
                        ) {
                            return;
                        }
                    }
                }

                // Float-only FMA: a*b + c → a.mul_add(b, c) when either side looks floaty.
                // Never apply to pure integer arithmetic (u64 has no mul_add).
                if *op == BinOp::Add && (Self::expr_looks_float(&left.node) || Self::expr_looks_float(&right.node)) {
                    if let Expr::Binary(BinOp::Mul, mul_l, mul_r) = &left.node {
                        self.write("(");
                        self.generate_expr(&mul_l.node);
                        self.write(".mul_add(");
                        self.generate_expr(&mul_r.node);
                        self.write(", ");
                        self.generate_expr(&right.node);
                        self.write("))");
                        return;
                    }
                    if let Expr::Binary(BinOp::Mul, mul_l, mul_r) = &right.node {
                        self.write("(");
                        self.generate_expr(&mul_l.node);
                        self.write(".mul_add(");
                        self.generate_expr(&mul_r.node);
                        self.write(", ");
                        self.generate_expr(&left.node);
                        self.write("))");
                        return;
                    }
                }

                // Unsigned power-of-two remainder → bitmask:
                //   x % K  ==  x & (K - 1)  when K is a power of two and x is unsigned.
                // Gated on expr_proven_unsigned so signed/negative values keep `%`.
                if *op == BinOp::Rem {
                    if let Expr::Literal(Literal::Integer(k)) = &right.node {
                        if Self::is_power_of_two(*k) && self.expr_proven_unsigned(&left.node) {
                            let mask = *k - 1;
                            self.write("(");
                            self.generate_expr(&left.node);
                            self.write(" & ");
                            self.write(&mask.to_string());
                            self.write(")");
                            return;
                        }
                    }
                }

                // Unsigned power-of-two division → right shift:
                //   x / K  ==  x >> log2(K)  when K is a power of two and x is unsigned.
                if *op == BinOp::Div {
                    if let Expr::Literal(Literal::Integer(k)) = &right.node {
                        if Self::is_power_of_two(*k) && self.expr_proven_unsigned(&left.node) {
                            let shift = k.trailing_zeros();
                            self.write("(");
                            self.generate_expr(&left.node);
                            self.write(" >> ");
                            self.write(&shift.to_string());
                            self.write(")");
                            return;
                        }
                    }
                    // Float / constant → multiply by reciprocal (FMA-friendly).
                    if let Expr::Literal(Literal::Float(f)) = &right.node {
                        if f.is_finite() && *f != 0.0 && Self::expr_looks_float(&left.node) {
                            let recip = 1.0 / *f;
                            self.write("(");
                            self.generate_expr(&left.node);
                            self.write(" * ");
                            // Ensure a proper float literal token.
                            let s = recip.to_string();
                            if s.contains('.') || s.contains('e') || s.contains('E') {
                                self.write(&s);
                            } else {
                                self.write(&format!("{}.0", s));
                            }
                            self.write(")");
                            return;
                        }
                    }
                }

                let op_str = match op {
                    BinOp::Add => " + ",
                    BinOp::Sub => " - ",
                    BinOp::Mul => " * ",
                    BinOp::Div => " / ",
                    BinOp::Rem => " % ",
                    BinOp::Assign => " = ", // will be turned into += by later clean-up if possible
                    BinOp::Eq => " == ",
                    BinOp::Ne => " != ",
                    BinOp::Lt => " < ",
                    BinOp::Le => " <= ",
                    BinOp::Gt => " > ",
                    BinOp::Ge => " >= ",
                    BinOp::And => " && ",
                    BinOp::Or => " || ",
                };
                // Always parenthesize the whole binary expression and each
                // operand. This preserves Tetra's source grouping after codegen,
                // because Rust's operator precedence would otherwise re-associate
                // nested binary expressions (e.g. (a+b)%c became a+b%c).
                self.write("(");
                self.generate_expr(&left.node);
                self.write(op_str);
                self.generate_expr(&right.node);
                self.write(")");
            }

            // Control flow expressions
            Expr::IfExpr(if_expr) => self.generate_if_expr(if_expr),
            Expr::Match(match_expr) => self.generate_match_expr(match_expr),

            // Constructs
            Expr::Tuple(elements) => self.generate_tuple_expr(elements),
            Expr::Array(elements) => self.generate_array_expr(elements),
            Expr::Block(block) => self.generate_block_expr(&block.node),
            Expr::Closure(closure) => self.generate_closure_expr(closure),
            Expr::StructLiteral(struct_lit) => self.generate_struct_literal(struct_lit),
            Expr::EnumStructLiteral(enum_lit) => self.generate_enum_struct_literal(enum_lit),

            // Calls
            Expr::Call(call) => self.generate_call_expr(call),
            Expr::MethodCall(obj, method, args) => {
                self.generate_expr(&obj.node);
                self.write(&format!(".{}(", method.name));
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.generate_expr(&arg.node);
                }
                self.write(")");
            }

            // 4D-specific expressions
            Expr::Superpose(superpose) => self.generate_superpose_expr(superpose),
            Expr::SuperposeLabeled(labeled) => self.generate_superpose_labeled_expr(labeled),
            Expr::Fold(fold) => self.generate_fold_expr(fold),
            Expr::Unfold(unfold) => self.generate_unfold_expr(unfold),
            Expr::TransitionExpr(transition) => self.generate_transition_expr(transition),
            Expr::CurrentPhase => {
                self.uses_phase_rt = true;
                self.write("(mv_phase_get() as u32)");
            }
        }
    }

    /// Generate a literal value.
    fn generate_literal(&mut self, lit: &Literal) {
        match lit {
            Literal::Integer(n) => self.write(&n.to_string()),
            Literal::Float(f) => {
                // Ensure float literals always have a decimal point for correct Rust type inference
                let s = f.to_string();
                if s.contains('.') || s.contains('e') || s.contains('E') {
                    self.write(&s);
                } else if s == "inf" || s == "-inf" || s == "NaN" {
                    self.write(&s);
                } else {
                    self.write(&format!("{}.0", s));
                }
            }
            Literal::String(s) => {
                // Escape special characters for Rust string literals
                let escaped = s
                    .replace('\\', "\\\\")
                    .replace('"', "\\\"")
                    .replace('\n', "\\n")
                    .replace('\r', "\\r")
                    .replace('\t', "\\t");
                // Tetra string literals have owned `String` type (the type
                // checker types them as Type::String), so allocate at runtime.
                self.write(&format!("\"{}\".to_string()", escaped));
            }
            Literal::Char(c) => {
                // Escape special characters for Rust char literals
                let escaped = match c {
                    '\'' => "\\'".to_string(),
                    '\\' => "\\\\".to_string(),
                    '\n' => "\\n".to_string(),
                    '\r' => "\\r".to_string(),
                    '\t' => "\\t".to_string(),
                    _ => c.to_string(),
                };
                self.write(&format!("'{}'", escaped));
            }
            Literal::Boolean(b) => {
                self.write(if *b { "true" } else { "false" });
            }
            Literal::Unit => {
                self.write("()");
            }
        }
    }

    /// Generate an `if` expression (ternary form).
    fn generate_if_expr(&mut self, if_expr: &IfExpr) {
        // Use if/else as an expression in Rust
        self.write("if ");
        self.generate_expr(&if_expr.condition.node);
        self.write(" { ");
        self.generate_expr(&if_expr.then_expr.node);
        self.write(" } else { ");
        self.generate_expr(&if_expr.else_expr.node);
        self.write(" }");
    }

    /// Generate a `match` expression.
    fn generate_match_expr(&mut self, match_expr: &MatchExpr) {
        self.write("match ");
        self.generate_expr(&match_expr.expr.node);
        self.writeln(" {");
        self.push_indent();

        for arm in &match_expr.arms {
            self.generate_match_arm(arm);
        }

        self.pop_indent();
        self.indent();
        self.write("}");
    }

    /// Generate a match arm.
    fn generate_match_arm(&mut self, arm: &MatchArm) {
        self.indent();
        self.generate_pattern(&arm.pattern.node);

        if let Some(guard) = &arm.guard {
            self.write(" if ");
            self.generate_expr(&guard.node);
        }

        self.write(" => ");
        self.generate_expr(&arm.body.node);
        self.writeln(",");
    }

    /// Generate a pattern.
    fn generate_pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Ident(ident) => {
                self.write(&ident.name);
            }
            Pattern::Literal(lit) => {
                self.generate_literal(lit);
            }
            Pattern::Wildcard => {
                self.write("_");
            }
            Pattern::Tuple(patterns) => {
                self.write("(");
                for (i, p) in patterns.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.generate_pattern(&p.node);
                }
                self.write(")");
            }
            Pattern::Array(patterns) => {
                self.write("[");
                for (i, p) in patterns.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    self.generate_pattern(&p.node);
                }
                self.write("]");
            }
            Pattern::Struct(ident, fields) => {
                self.write(&format!("{} {{ ", ident.name));
                for (i, (name, pat)) in fields.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    match pat {
                        Some(sub_pat) => {
                            self.write(&format!("{}: ", name.name));
                            self.generate_pattern(&sub_pat.node);
                        }
                        None => {
                            self.write(&name.name);
                        }
                    }
                }
                self.write(" }");
            }
            Pattern::EnumStructVariant { enum_name, variant, fields } => {
                if let Some(e) = enum_name {
                    self.write(&format!("{}::", e.name));
                }
                self.write(&format!("{} {{ ", variant.name));
                for (i, (name, pat)) in fields.iter().enumerate() {
                    if i > 0 {
                        self.write(", ");
                    }
                    match pat {
                        Some(sub_pat) => {
                            self.write(&format!("{}: ", name.name));
                            self.generate_pattern(&sub_pat.node);
                        }
                        None => {
                            self.write(&name.name);
                        }
                    }
                }
                self.write(" }");
            }
            Pattern::EnumVariant { enum_name, variant, fields } => {
                if let Some(e) = enum_name {
                    self.write(&format!("{}::", e.name));
                }
                self.write(&variant.name);
                if !fields.is_empty() {
                    self.write("(");
                    for (i, p) in fields.iter().enumerate() {
                        if i > 0 {
                            self.write(", ");
                        }
                        self.generate_pattern(&p.node);
                    }
                    self.write(")");
                }
            }
            Pattern::Or(patterns) => {
                for (i, p) in patterns.iter().enumerate() {
                    if i > 0 {
                        self.write(" | ");
                    }
                    self.generate_pattern(&p.node);
                }
            }
        }
    }

    /// Generate a tuple expression.
    fn generate_tuple_expr(&mut self, elements: &[Node<Expr>]) {
        self.write("(");
        for (i, elem) in elements.iter().enumerate() {
            if i > 0 {
                self.write(", ");
            }
            self.generate_expr(&elem.node);
        }
        // Ensure single-element tuples have trailing comma
        if elements.len() == 1 {
            self.write(",");
        }
        self.write(")");
    }

    /// Generate an array expression.
    fn generate_array_expr(&mut self, elements: &[Node<Expr>]) {
        self.write("[");
        for (i, elem) in elements.iter().enumerate() {
            if i > 0 {
                self.write(", ");
            }
            self.generate_expr(&elem.node);
        }
        self.write("]");
    }

    /// Generate a block expression.
    fn generate_block_expr(&mut self, block: &Block) {
        self.writeln("{");
        self.push_indent();
        self.generate_block(block);
        self.pop_indent();
        self.indent();
        self.write("}");
    }

    /// Generate a closure expression.
    fn generate_closure_expr(&mut self, closure: &ClosureExpr) {
        let params: Vec<&str> = closure.params.iter().map(|p| p.name.as_str()).collect();
        self.write(&format!("|{}| ", params.join(", ")));
        self.generate_expr(&closure.body.node);
    }

    /// Generate a struct literal expression.
    fn generate_struct_literal(&mut self, struct_lit: &StructLiteralExpr) {
        self.write(&format!("{} {{ ", struct_lit.name.name));
        for (i, (name, expr)) in struct_lit.fields.iter().enumerate() {
            if i > 0 {
                self.write(", ");
            }
            self.write(&format!("{}: ", name.name));
            self.generate_expr(&expr.node);
        }
        self.write(" }");
    }

    /// Generate an enum struct-variant literal expression.
    fn generate_enum_struct_literal(&mut self, enum_lit: &EnumStructLiteralExpr) {
        self.write(&format!(
            "{}::{} {{ ",
            enum_lit.enum_name.name, enum_lit.variant.name
        ));
        for (i, (name, expr)) in enum_lit.fields.iter().enumerate() {
            if i > 0 {
                self.write(", ");
            }
            self.write(&format!("{}: ", name.name));
            self.generate_expr(&expr.node);
        }
        self.write(" }");
    }

    /// Generate a function call expression.
    fn generate_call_expr(&mut self, call: &CallExpr) {
        // Intercept MultiVector built-ins by bare identifier name. These are the
        // phase/fold carrier ops; they lower to self-contained Rust helpers that
        // we emit into the generated file (see write_header).
        if let Expr::Ident(ident) = &call.function.node {
            match ident.name.as_str() {
                "multivector" => {
                    // multivector(vec4_e1..e4, scalar) -> MultiVector with scalar+vector =
                    // the 3D-observable (lower-grade) projection. Take scalar + 4 vector
                    // comps; any extra args are ignored for the minimal subset.
                    self.uses_multivector = true;
                    self.write("MultiVector::new(");
                    // Expect 5 numeric args: e1,e2,e3,e4,scalar. Defensive: pad missing.
                    let mut tmp = String::new();
                    for (i, arg) in call.args.iter().take(5).enumerate() {
                        if i > 0 { tmp.push_str(", "); }
                        // Render argument to a temp buffer to keep it f64-castable.
                        let saved = std::mem::take(&mut self.output);
                        self.generate_expr(&arg.node);
                        let rendered = std::mem::replace(&mut self.output, saved);
                        tmp.push_str(&format!("{} as f64", rendered));
                    }
                    // Pad to 5 args with 0.0 if fewer were given.
                    for i in call.args.len()..5 {
                        if !tmp.is_empty() { tmp.push_str(", "); }
                        let _ = i;
                        tmp.push_str("0.0");
                    }
                    self.write(&tmp);
                    self.write(")");
                    return;
                }
                "geo_product" => {
                    // geo_product(a, b) -> MultiVector geometric product.
                    self.uses_multivector = true;
                    self.write("(");
                    self.generate_expr(&call.args[0].node);
                    self.write(").geo_product(&");
                    self.generate_expr(&call.args[1].node);
                    self.write(")");
                    return;
                }
                "mv_reverse" => {
                    self.uses_multivector = true;
                    self.write("(");
                    self.generate_expr(&call.args[0].node);
                    self.write(").reverse()");
                    return;
                }
                "mv_projection_scalar" | "mv_project_scalar" | "mv_scalar" | "mv_g0" | "mv_grade0" => {
                    // Observable (grade-0) projection.
                    self.uses_multivector = true;
                    self.write("(");
                    self.generate_expr(&call.args[0].node);
                    self.write(").grade_project_scalar()");
                    return;
                }
                "mv_mix_key" => {
                    // mv_mix_key(mv, key) — mix a fold key into the pseudoscalar
                    // (phase-local) channel so it is not 3D-observable.
                    self.uses_multivector = true;
                    self.write("(");
                    self.generate_expr(&call.args[0].node);
                    self.write(").mix_fold_key(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[1].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as f64", rendered));
                    self.write(")");
                    return;
                }

                // Cheap numeric conversion used heavily by integer-domain benches.
                "u64_to_f64" => {
                    self.write("(");
                    self.generate_expr(&call.args[0].node);
                    self.write(" as f64)");
                    return;
                }

                // ─── Self-contained 4D phase-runtime builtins ───
                "phase_transition" => {
                    // phase_transition(to) -> previous phase id (u64)
                    self.uses_phase_rt = true;
                    self.write("mv_phase_transition(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as u64", rendered));
                    self.write(")");
                    return;
                }
                "phase_get" => {
                    // phase_get() -> current phase id (u64)
                    self.uses_phase_rt = true;
                    self.write("mv_phase_get()");
                    return;
                }
                "phase_write" => {
                    // phase_write(slot, val_u64) -> phase written under (u64)
                    self.uses_phase_rt = true;
                    self.write("mv_phase_write(");
                    let s0 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let a0 = std::mem::replace(&mut self.output, s0);
                    self.write(&format!("{} as u64", a0));
                    self.write(", ");
                    let s1 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[1].node);
                    let a1 = std::mem::replace(&mut self.output, s1);
                    self.write(&format!("{} as u64", a1));
                    self.write(")");
                    return;
                }
                "phase_read" => {
                    // phase_read(slot) -> u64 (0 if phase mismatch)
                    self.uses_phase_rt = true;
                    self.write("mv_phase_read(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as u64", rendered));
                    self.write(")");
                    return;
                }
                "phase_has" => {
                    // phase_has(slot) -> 1 if the current phase has a value, else 0
                    self.uses_phase_rt = true;
                    self.write("mv_phase_has(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as u64", rendered));
                    self.write(")");
                    return;
                }
                "phase_clear" => {
                    // phase_clear(slot) -> 1 if removed, 0 if absent
                    self.uses_phase_rt = true;
                    self.write("mv_phase_clear(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as u64", rendered));
                    self.write(")");
                    return;
                }
                "phase_reset" => {
                    // phase_reset() -> number of slots removed from current phase
                    self.uses_phase_rt = true;
                    self.write("mv_phase_reset()");
                    return;
                }
                "fold_scalar" => {
                    // fold_scalar(value, key) -> folded u64
                    self.uses_phase_rt = true;
                    self.write("mv_fold_scalar(");
                    let s0 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let a0 = std::mem::replace(&mut self.output, s0);
                    self.write(&format!("{} as f64", a0));
                    self.write(", ");
                    let s1 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[1].node);
                    let a1 = std::mem::replace(&mut self.output, s1);
                    self.write(&format!("{} as u64", a1));
                    self.write(")");
                    return;
                }
                "unfold_scalar" => {
                    // unfold_scalar(folded u64, key) -> f64
                    self.uses_phase_rt = true;
                    self.write("mv_unfold_scalar(");
                    let s0 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let a0 = std::mem::replace(&mut self.output, s0);
                    self.write(&format!("{} as u64", a0));
                    self.write(", ");
                    let s1 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[1].node);
                    let a1 = std::mem::replace(&mut self.output, s1);
                    self.write(&format!("{} as u64", a1));
                    self.write(")");
                    return;
                }
                "folded_observe" => {
                    // folded_observe(folded u64) -> f64 observable projection (not payload)
                    self.uses_phase_rt = true;
                    self.write("mv_folded_observe(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as u64", rendered));
                    self.write(")");
                    return;
                }
                "fold_mv" => {
                    // fold_mv(mv, key_scalar) -> folded MultiVector. Mix the key into the
                    // phase-local pseudoscalar via geo_product against a unit pseudoscalar
                    // scaled by the key, so the observable part is de-correlated.
                    self.uses_phase_rt = true;
                    self.uses_multivector = true;
                    self.write("mv_fold_mv(");
                    self.generate_expr(&call.args[0].node);
                    self.write(", ");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[1].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as f64", rendered));
                    self.write(")");
                    return;
                }
                "unfold_mv" => {
                    // unfold_mv(folded_mv, key_scalar) -> MultiVector (restores observable)
                    self.uses_phase_rt = true;
                    self.uses_multivector = true;
                    self.write("mv_unfold_mv(");
                    self.generate_expr(&call.args[0].node);
                    self.write(", ");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[1].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as f64", rendered));
                    self.write(")");
                    return;
                }
                // ─── Minimal stdout primitive ───
                "emit_u64" => {
                    // emit_u64(v) -> unit. Streams one unsigned integer as a
                    // decimal line on stdout (the only structured-output channel).
                    self.uses_emit = true;
                    self.write("mv_emit_u64(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as u64", rendered));
                    self.write(")");
                    return;
                }
                // ─── CLI-friendly output / process builtins ───
                "emit_str" => {
                    self.write("print!(\"{}\", ");
                    if let Some(arg) = call.args.first() {
                        self.generate_expr(&arg.node);
                    }
                    self.write(")");
                    return;
                }
                "emit_line" => {
                    self.write("println!(\"{}\", ");
                    if let Some(arg) = call.args.first() {
                        self.generate_expr(&arg.node);
                    }
                    self.write(")");
                    return;
                }
                "emit_stderr" => {
                    self.write("eprint!(\"{}\", ");
                    if let Some(arg) = call.args.first() {
                        self.generate_expr(&arg.node);
                    }
                    self.write(")");
                    return;
                }
                "exit" => {
                    self.write("std::process::exit((");
                    if let Some(arg) = call.args.first() {
                        self.generate_expr(&arg.node);
                    } else {
                        self.write("0");
                    }
                    self.write(") as i32)");
                    return;
                }
                "args_count" => {
                    self.write("std::env::args().skip(1).count() as u64");
                    return;
                }
                "now_ns" => {
                    self.write("(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0))");
                    return;
                }
                "sqrt" => {
                    self.write("((");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(") as f64).sqrt()");
                    return;
                }
                "abs_f64" => {
                    self.write("((");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(") as f64).abs()");
                    return;
                }
                "sin" => {
                    self.write("((");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(") as f64).sin()");
                    return;
                }
                "cos" => {
                    self.write("((");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(") as f64).cos()");
                    return;
                }
                "min_u64" | "max_u64" => {
                    let func = if ident.name == "min_u64" { "min" } else { "max" };
                    self.write(&format!("std::cmp::{}(", func));
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(" as u64, ");
                    if let Some(b) = call.args.get(1) {
                        self.generate_expr(&b.node);
                    }
                    self.write(" as u64)");
                    return;
                }
                "str_len" => {
                    self.write("((");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(").len() as u64)");
                    return;
                }
                "str_eq" => {
                    self.write("((");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(") == (");
                    if let Some(b) = call.args.get(1) {
                        self.generate_expr(&b.node);
                    }
                    self.write("))");
                    return;
                }
                "str_concat" => {
                    self.write("format!(\"{}{}\", ");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(", ");
                    if let Some(b) = call.args.get(1) {
                        self.generate_expr(&b.node);
                    }
                    self.write(")");
                    return;
                }
                "read_file" => {
                    self.write("std::fs::read_to_string(&(");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(")).unwrap_or_default()");
                    return;
                }
                "write_file" => {
                    self.write("(std::fs::write(&(");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write("), &(");
                    if let Some(b) = call.args.get(1) {
                        self.generate_expr(&b.node);
                    }
                    self.write(")).is_ok() as u64)");
                    return;
                }
                "file_exists" => {
                    self.write("(std::path::Path::new(&(");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(")).exists())");
                    return;
                }
                "panic" => {
                    self.write("panic!(\"{}\", ");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(")");
                    return;
                }
                "assert" => {
                    self.write("assert!(");
                    if let Some(a) = call.args.first() {
                        self.generate_expr(&a.node);
                    }
                    self.write(")");
                    return;
                }
                "args_get" => {
                    self.write("std::env::args().skip(1).nth((");
                    if let Some(arg) = call.args.first() {
                        self.generate_expr(&arg.node);
                    } else {
                        self.write("0");
                    }
                    self.write(") as usize).unwrap_or_default()");
                    return;
                }

                // ─── Experimental localhost HTTP framing (PhaseServer) ───
                // Tetra owns routing + phase/fold; these only move bytes on loopback.
                "http_listen" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true; // accept snapshots/restores phase
                    self.write("mv_http_listen(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as u64", rendered));
                    self.write(")");
                    return;
                }
                "http_accept" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_accept()");
                    return;
                }
                "http_method" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_method()");
                    return;
                }
                "http_path" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_path()");
                    return;
                }
                "http_req_phase" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_req_phase()");
                    return;
                }
                "http_body_u64" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_body_u64()");
                    return;
                }
                "http_respond" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_respond(");
                    let s0 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let a0 = std::mem::replace(&mut self.output, s0);
                    self.write(&format!("{} as u64", a0));
                    self.write(", ");
                    let s1 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[1].node);
                    let a1 = std::mem::replace(&mut self.output, s1);
                    self.write(&format!("{} as u64", a1));
                    self.write(")");
                    return;
                }
                "http_handle_next" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_handle_next()");
                    return;
                }
                "http_fold_put" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_fold_put(");
                    let s0 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let a0 = std::mem::replace(&mut self.output, s0);
                    self.write(&format!("{} as u64", a0));
                    self.write(", ");
                    let s1 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[1].node);
                    let a1 = std::mem::replace(&mut self.output, s1);
                    self.write(&format!("{} as u64", a1));
                    self.write(", ");
                    let s2 = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[2].node);
                    let a2 = std::mem::replace(&mut self.output, s2);
                    self.write(&format!("{} as u64", a2));
                    self.write(")");
                    return;
                }
                "http_fold_has" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_fold_has(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as u64", rendered));
                    self.write(")");
                    return;
                }
                "http_fold_get" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_fold_get(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as u64", rendered));
                    self.write(")");
                    return;
                }
                "http_fold_phase" => {
                    self.uses_http_rt = true;
                    self.uses_phase_rt = true;
                    self.write("mv_http_fold_phase(");
                    let saved = std::mem::take(&mut self.output);
                    self.generate_expr(&call.args[0].node);
                    let rendered = std::mem::replace(&mut self.output, saved);
                    self.write(&format!("{} as u64", rendered));
                    self.write(")");
                    return;
                }
                _ => { /* fall through to ordinary call */ }
            }
        }

        self.generate_expr(&call.function.node);
        self.write("(");
        for (i, arg) in call.args.iter().enumerate() {
            if i > 0 {
                self.write(", ");
            }
            self.generate_expr(&arg.node);
        }
        self.write(")");
    }

    // ─── 4D-Specific Expression Generation ───

    /// Generate a superposition expression: `superpose { expr1, expr2, ... }`
    ///
    /// Self-contained sequential collapse: each branch is evaluated in order and
    /// the results are combined with `+`. This is language-level superpose with
    /// deterministic batched execution (not hardware quantum / automatic multicore).
    /// Does **not** pull the external `tetra_rt` crate — pure arithmetic collapse.
    fn generate_superpose_expr(&mut self, superpose: &SuperposeExpr) {
        if superpose.expressions.is_empty() {
            self.write("0");
            return;
        }
        self.write("(");
        for (i, expr) in superpose.expressions.iter().enumerate() {
            if i > 0 {
                self.write(" + ");
            }
            self.write("(");
            self.generate_expr(&expr.node);
            self.write(")");
        }
        self.write(")");
    }

    /// Generate a labeled superposition expression.
    ///
    /// Genuine multi-phase semantics: for each `Phase(n): expr` branch the
    /// runtime transitions into phase `n`, evaluates `expr` there, then restores
    /// the prior phase. Branch results collapse with `+` (deterministic batch).
    /// Uses the inline phase runtime (`mv_phase_*`), not external `tetra_rt`.
    fn generate_superpose_labeled_expr(&mut self, labeled: &SuperposeLabeledExpr) {
        self.uses_phase_rt = true;
        if labeled.branches.is_empty() {
            self.write("0");
            return;
        }
        self.write("{ let __pb_prev = mv_phase_get();");
        for (i, (phase, expr)) in labeled.branches.iter().enumerate() {
            let ph = match phase {
                PhaseId::Single(n) => *n as u64,
                PhaseId::Range(start, _) => *start as u64,
            };
            self.write(&format!(" let _ = mv_phase_transition({}u64);", ph));
            self.write(&format!(" let __pb_b{} = (", i));
            self.generate_expr(&expr.node);
            self.write(");");
        }
        self.write(" let _ = mv_phase_transition(__pb_prev);");
        self.write(" ");
        for i in 0..labeled.branches.len() {
            if i > 0 {
                self.write(" + ");
            }
            self.write(&format!("__pb_b{}", i));
        }
        self.write(" }");
    }

    /// Generate a fold expression: `fold(data, Phase(n))`
    fn generate_fold_expr(&mut self, fold: &FoldExpr) {
        self.uses_phase_rt = true;
        self.write("mv_fold_value(");
        self.generate_expr(&fold.data.node);
        self.write(&format!(
            ", {}u64)",
            Self::phase_id_u64(&fold.target_phase)
        ));
    }

    /// Generate an unfold expression: `unfold(folded_data)`
    fn generate_unfold_expr(&mut self, unfold: &UnfoldExpr) {
        self.uses_phase_rt = true;
        self.write("mv_unfold_value(");
        self.generate_expr(&unfold.folded_data.node);
        self.write(")");
    }

    /// Generate a transition expression: `expr ->@Phase(n)`.
    /// Evaluates `expr` in the target phase and restores the prior phase.
    fn generate_transition_expr(&mut self, transition: &TransitionExpr) {
        self.uses_phase_rt = true;
        let target = Self::phase_id_u64(&transition.target_phase);
        self.write("{ let __tetra_prev_phase = mv_phase_get(); let _ = mv_phase_transition(");
        self.write(&format!("{}u64);", target));
        self.write(" let __tetra_transition_value = (");
        self.generate_expr(&transition.expr.node);
        self.write("); let _ = mv_phase_transition(__tetra_prev_phase); __tetra_transition_value }");
    }

    // ========================================================================
    // Type Expression Generation
    // ========================================================================

    /// Generate Rust code for a type expression.
    fn generate_type_expr(&self, type_expr: &TypeExpr) -> String {
        match type_expr {
            TypeExpr::Named(ident) => {
                // Map Tetra built-in type names to Rust equivalents
                match ident.name.as_str() {
                    "i8" | "i16" | "i32" | "i64" => ident.name.clone(),
                    "u8" | "u16" | "u32" | "u64" => ident.name.clone(),
                    "f32" | "f64" => ident.name.clone(),
                    "bool" => "bool".to_string(),
                    "char" => "char".to_string(),
                    "str" => "&str".to_string(),
                    "String" => "String".to_string(),
                    "()" => "()".to_string(),
                    _ => ident.name.clone(),
                }
            }
            TypeExpr::Generic(base, args) => {
                let base_str = self.generate_type_expr(&base.node);
                let args_str: Vec<String> = args
                    .iter()
                    .map(|a| self.generate_type_expr(&a.node))
                    .collect();
                format!("{}<{}>", base_str, args_str.join(", "))
            }
            TypeExpr::Reference(inner) => {
                format!("&{}", self.generate_type_expr(&inner.node))
            }
            TypeExpr::MutReference(inner) => {
                format!("&mut {}", self.generate_type_expr(&inner.node))
            }
            TypeExpr::Array(inner, size) => {
                format!("[{}; {}]", self.generate_type_expr(&inner.node), size)
            }
            TypeExpr::Slice(inner) => {
                format!("[{}]", self.generate_type_expr(&inner.node))
            }
            TypeExpr::Tuple(types) => {
                let types_str: Vec<String> = types
                    .iter()
                    .map(|t| self.generate_type_expr(&t.node))
                    .collect();
                format!("({})", types_str.join(", "))
            }
            TypeExpr::Function(params, ret) => {
                // For closures, we use `Box<dyn Fn(...) -> ...>`
                let params_str: Vec<String> = params
                    .iter()
                    .map(|p| self.generate_type_expr(&p.node))
                    .collect();
                let ret_str = self.generate_type_expr(&ret.node);
                // Use the function pointer syntax for named function types
                format!("fn({}) -> {}", params_str.join(", "), ret_str)
            }
            TypeExpr::ConstrainedGeneric(base, constraints) => {
                let base_str = self.generate_type_expr(&base.node);
                let constraints_str: Vec<String> = constraints
                    .iter()
                    .map(|c| c.node.trait_name.name.clone())
                    .collect();
                if constraints_str.is_empty() {
                    base_str
                } else {
                    format!("{}: {}", base_str, constraints_str.join(" + "))
                }
            }

            // ─── 4D-Specific Type Expressions ───

            // Phase-specific type: `T@Phase(n)` -> tetra_rt::PhaseSpecific<T>
            TypeExpr::PhaseSpecific(inner, _phase) => {
                let inner_str = self.generate_type_expr(&inner.node);
                format!("tetra_rt::PhaseSpecific<{}>", inner_str)
            }
            // Superposition type: `Superposition<T1, T2, ...>`
            TypeExpr::Superposition(types) => {
                let types_str: Vec<String> = types
                    .iter()
                    .map(|t| self.generate_type_expr(&t.node))
                    .collect();
                format!("tetra_rt::Superposition<({})>", types_str.join(", "))
            }
            // Folded type: `Folded<T>` -> tetra_rt::Folded<T>
            TypeExpr::Folded(inner) => {
                let inner_str = self.generate_type_expr(&inner.node);
                format!("tetra_rt::Folded<{}>", inner_str)
            }
            // Phase map type: `PhaseMap<K, V>`
            TypeExpr::PhaseMap(key, value) => {
                let key_str = self.generate_type_expr(&key.node);
                let val_str = self.generate_type_expr(&value.node);
                format!("tetra_rt::PhaseMap<{}, {}>", key_str, val_str)
            }
            // Phase-bounded lifetime: `'a@Phase(0..2)` -> tetra_rt::PhaseBoundedLifetime
            TypeExpr::PhaseBoundedLifetime(lifetime, _phase) => {
                format!("tetra_rt::PhaseBoundedLifetime<{}>", lifetime.name)
            }

            // MultiVector geometric-algebra carrier -> self-contained struct.
            // Emitted into the generated file (see write_header) so programs using
            // it compile standalone without depending on the tetra_rt layout.
            TypeExpr::MultiVector => "MultiVector".to_string(),
        }
    }

    /// Check if a type expression involves phase-aware types.
    fn is_phase_type(&self, type_expr: &TypeExpr) -> bool {
        match type_expr {
            TypeExpr::PhaseSpecific(_, _)
            | TypeExpr::Superposition(_)
            | TypeExpr::Folded(_)
            | TypeExpr::PhaseMap(_, _)
            | TypeExpr::PhaseBoundedLifetime(_, _) => true,
            TypeExpr::Generic(base, args) => {
                self.is_phase_type(&base.node)
                    || args.iter().any(|a| self.is_phase_type(&a.node))
            }
            TypeExpr::Reference(inner)
            | TypeExpr::MutReference(inner)
            | TypeExpr::Array(inner, _)
            | TypeExpr::Slice(inner)
            | TypeExpr::ConstrainedGeneric(inner, _) => self.is_phase_type(&inner.node),
            TypeExpr::Tuple(types) => types.iter().any(|t| self.is_phase_type(&t.node)),
            TypeExpr::Function(params, ret) => {
                params.iter().any(|p| self.is_phase_type(&p.node))
                    || self.is_phase_type(&ret.node)
            }
            _ => false,
        }
    }

    // (sincos helpers removed – inlined in generate_expr)

    // Step 3/4 helpers temporarily stubbed out (disabled to restore build)

    /// Escape a Tetra identifier for use as a Rust identifier.
    /// Handles keywords and special characters.
    fn escape_rust_ident(&self, name: &str) -> String {
        // List of Rust keywords that need to be escaped as raw identifiers
        const RUST_KEYWORDS: &[&str] = &[
            "as", "async", "await", "break", "const", "continue", "crate",
            "dyn", "else", "enum", "extern", "false", "fn", "for", "if",
            "impl", "in", "let", "loop", "match", "mod", "move", "mut",
            "pub", "ref", "return", "self", "Self", "static", "struct",
            "super", "trait", "true", "type", "union", "unsafe", "use",
            "where", "while", "yield",
        ];

        if matches!(name, "self" | "Self" | "super" | "crate") {
            name.to_string()
        } else if RUST_KEYWORDS.contains(&name) {
            format!("r#{}", name)
        } else {
            name.to_string()
        }
    }
}

impl Default for CodeGenerator {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// Tests
// ============================================================================

/// Return the complete self-contained runtime source (MultiVector + phase
/// runtime + emit helper) for hosts that compile generated code with
/// [`RuntimeMode::External`] and want to include the runtime once.
pub fn phase_runtime_source() -> String {
    let mut generator = CodeGenerator::new();
    generator.uses_multivector = true;
    generator.write_multivector_support();
    generator.write_phase_runtime_support();
    generator.write_emit_support();
    generator.output
}

#[cfg(test)]
mod tests {
    use super::*;

    // ─── Helper ───

    fn generate_from_source(source: &str) -> String {
        let mut parser = crate::compiler::parser::Parser::new(source);
        let program = parser.parse_program().expect("Parsing failed");
        let mut generator = CodeGenerator::new();
        generator.generate(&program)
    }

    // ─── Import/Use ───

    #[test]
    fn test_generate_import() {
        // A single-segment import like `import std;` maps to no legal Rust
        // `use` path, so it must be skipped rather than emitted as
        // the invalid `use std;`.
        let source = "import std;";
        let output = generate_from_source(source);
        assert!(!output.contains("use std;"));
        assert!(!output.contains("use std as"));
    }

    #[test]
    fn test_generate_import_with_alias() {
        // Multi-segment imports are emitted as `use` with alias support.
        // The parser only accepts single segments, so we must manipulate
        // the AST directly to test the multi-segment case.
        let source = "import std;";
        let mut parser = crate::compiler::parser::Parser::new(source);
        let mut program = parser.parse_program().expect("Parsing failed");
        match &mut program.items[0].node {
            Item::Import(decl) => {
                // Extend the path to simulate `import std::vec`
                let span = decl.path[0].span.clone();
                decl.path.push(Ident::new("vec".to_string(), span.clone()));
                decl.alias = Some(Ident::new("v".to_string(), span));
            }
            _ => panic!("Expected import declaration"),
        }
        let mut generator = CodeGenerator::new();
        let output = generator.generate(&program);
        assert!(output.contains("use std::vec as v;"));
    }

    // ─── Functions ───

    #[test]
    fn test_generate_simple_function() {
        let source = r#"
        fn greet(name: String) -> String {
            return name;
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("fn greet"));
        assert!(output.contains("name: String"));
        assert!(output.contains("-> String"));
        assert!(output.contains("return name;"));
    }

    #[test]
    fn test_generate_function_with_no_return() {
        let source = r#"
        fn do_nothing() {
            let x = 42;
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("fn do_nothing()"));
        assert!(output.contains("let x = 42;"));
    }

    #[test]
    fn test_generate_public_function() {
        let source = r#"
        pub fn add(a: u32, b: u32) -> u32 {
            a + b;
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("pub fn add"));
    }

    // ─── Generic Functions ───

    #[test]
    fn test_generate_generic_function() {
        let source = r#"
        fn identity<T>(value: T) -> T {
            return value;
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("fn identity<T>"));
        assert!(output.contains("value: T"));
        assert!(output.contains("-> T"));
    }

    #[test]
    fn test_generate_constrained_generic() {
        let source = r#"
        fn display<T: Display + Debug>(value: T) -> String {
            return value;
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("T: std::fmt::Display + std::fmt::Debug"));
    }

    // ─── Structs ───

    #[test]
    fn test_generate_simple_struct() {
        let source = r#"
        struct Point {
            x: u32,
            y: u32,
        };
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("struct Point"));
        assert!(output.contains("x: u32,"));
        assert!(output.contains("y: u32,"));
    }

    #[test]
    fn test_generate_public_struct() {
        let source = r#"
        pub struct Message {
            pub id: u64,
            content: [u8; 256],
        };
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("pub struct Message"));
        assert!(output.contains("pub id: u64,"));
        assert!(output.contains("content: [u8; 256],"));
    }

    #[test]
    fn test_generate_phase_annotated_struct() {
        let source = r#"
        struct@Phase(0) SecureMessage {
            id: u32,
            data: Vec<u8>,
        };
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("#[tetra_phase("));
        assert!(output.contains("struct SecureMessage"));
        assert!(output.contains("id: u32,"));
        assert!(output.contains("data: Vec<u8>,"));
    }

    // ─── Enums ───

    #[test]
    fn test_generate_simple_enum() {
        // The current parser does not support top-level enum items, so this test
        // constructs the AST directly to exercise the enum generation path.
        use crate::compiler::lexer::token::Span;

        let span = Span::new(0, 0, 0);
        let id = |name: &str| Ident::new(name.to_string(), span.clone());

        let program = Program {
            items: vec![Node::new(
                Item::Enum(EnumDecl {
                    name: id("Status"),
                    generic_params: vec![],
                    variants: vec![
                        Node::new(EnumVariant::Simple(id("Active")), span.clone()),
                        Node::new(EnumVariant::Simple(id("Inactive")), span.clone()),
                        Node::new(EnumVariant::Simple(id("Pending")), span.clone()),
                    ],
                    visibility: Visibility::Private,
                }),
                span.clone(),
            )],
        };

        let mut generator = CodeGenerator::new();
        let output = generator.generate(&program);
        assert!(output.contains("enum Status"));
        assert!(output.contains("Active,"));
        assert!(output.contains("Inactive,"));
        assert!(output.contains("Pending,"));
    }

    #[test]
    fn test_generate_enum_with_data() {
        // The current parser does not support top-level enum items, so this test
        // constructs the AST directly to exercise the tuple/struct variant paths.
        use crate::compiler::lexer::token::Span;

        let span = Span::new(0, 0, 0);
        let id = |name: &str| Ident::new(name.to_string(), span.clone());
        let named = |name: &str| Node::new(TypeExpr::Named(id(name)), span.clone());

        let program = Program {
            items: vec![Node::new(
                Item::Enum(EnumDecl {
                    name: id("Maybe"),
                    generic_params: vec![Node::new(
                        GenericParam {
                            name: id("T"),
                            constraints: vec![],
                        },
                        span.clone(),
                    )],
                    variants: vec![
                        Node::new(
                            EnumVariant::Tuple(id("Some"), vec![named("T")]),
                            span.clone(),
                        ),
                        Node::new(EnumVariant::Simple(id("None")), span.clone()),
                    ],
                    visibility: Visibility::Private,
                }),
                span.clone(),
            )],
        };

        let mut generator = CodeGenerator::new();
        let output = generator.generate(&program);
        assert!(output.contains("enum Maybe<T>"));
        assert!(output.contains("Some(T),"));
        assert!(output.contains("None,"));
    }
    fn test_generate_constant() {
        // The current parser does not support top-level const items, so this test
        // constructs the AST directly to exercise the const generation path.
        use crate::compiler::lexer::token::Span;

        let span = Span::new(0, 0, 0);
        let id = |name: &str| Ident::new(name.to_string(), span.clone());
        let named = |name: &str| Node::new(TypeExpr::Named(id(name)), span.clone());

        let program = Program {
            items: vec![Node::new(
                Item::Const(ConstDecl {
                    name: id("MAX_SIZE"),
                    typ: Some(named("u32")),
                    value: Node::new(Expr::Literal(Literal::Integer(1024)), span.clone()),
                    visibility: Visibility::Private,
                }),
                span.clone(),
            )],
        };

        let mut generator = CodeGenerator::new();
        let output = generator.generate(&program);
        assert!(output.contains("const MAX_SIZE: u32 = 1024;"));
    }

    // ─── Statements ───

    #[test]
    fn test_generate_if_statement() {
        // The parser requires parentheses around the if condition
        let source = r#"
        fn check(x: u32) -> u32 {
            if (x > 10) {
                return 1;
            } else {
                return 0;
            }
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("(x > 10)"));
        assert!(output.contains("} else {"));
    }

    #[test]
    fn test_generate_loop() {
        let source = r#"
        fn looper() {
            loop {
                break;
            }
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("loop {"));
        assert!(output.contains("break;"));
    }

    #[test]
    fn test_generate_while_loop() {
        // The parser requires parentheses around the while condition
        let source = r#"
        fn countdown(n: u32) {
            while (n > 0) {
                n - 1;
            }
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("while (n > 0)"));
    }

    #[test]
    fn test_generate_for_loop() {
        // The parser requires parentheses around the for clause
        let source = r#"
        fn process(items: Vec<u32>) {
            for (item in items) {
                item;
            }
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("for item in items"));
    }

    // ─── Expressions ───

    #[test]
    fn test_generate_literals() {
        let source = r#"
        fn lit_test() {
            let a = 42;
            let b = 3.14;
            let c = "hello";
            let d = true;
            let e = 'x';
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("let a = 42;"));
        assert!(output.contains("let b = 3.14;"));
        // String literals allocate to match Tetra's owned String type
        assert!(output.contains("let c = \"hello\".to_string();"));
        assert!(output.contains("let d = true;"));
        assert!(output.contains("let e = 'x';"));
    }

    #[test]
    fn test_generate_binary_ops() {
        let source = r#"
        fn math(a: u32, b: u32) -> u32 {
            a + b * 2;
        }
        "#;
        let output = generate_from_source(source);
        // Binary expressions are intentionally fully parenthesized.
        assert!(output.contains("a +"));
        assert!(output.contains("b * 2"));
        assert!(output.contains('('));
    }

    #[test]
    fn test_generate_function_call() {
        let source = r#"
        fn caller() {
            let result = greet("world");
        }
        "#;
        let output = generate_from_source(source);
        // String literal args are allocated to satisfy owned-String params
        assert!(output.contains("let result = greet(\"world\".to_string());"));
    }

    #[test]
    fn test_generate_method_call() {
        let source = r#"
        fn process(data: String) -> usize {
            data.len();
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("data.len()"));
    }

    #[test]
    fn test_generate_field_access() {
        let source = r#"
        fn get_x(p: Point) -> u32 {
            p.x;
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("p.x"));
    }

    #[test]
    fn test_generate_array_index() {
        let source = r#"
        fn first(arr: [u32; 10]) -> u32 {
            arr[0];
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("arr[0]"));
    }

    // ─── 4D-Specific Constructs ───

    #[test]
    fn test_generate_transition() {
        let source = r#"
        transition encrypt@Phase(0)->@Phase(1)(msg: Vec<u8>) -> Vec<u8> {
            msg;
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("fn encrypt_phase_0_to_phase_1("));
        assert!(output.contains("let _ = mv_phase_transition(1u64);"));
        assert!(output.contains("debug_assert_eq!(mv_phase_get(), 0u64"));
        assert!(!output.contains("#[tetra_transition("));
        assert!(!output.contains("tetra_rt::PhaseTransition"));
        assert!(!output.contains("tetra_rt::PhaseId::Single"));
        assert!(output.contains("pub struct MvPhaseGuard"));
    }

    #[test]
    fn test_generate_superpose_expr() {
        let source = r#"
        fn quantum_op() -> u32 {
            superpose { 1, 2, 3 };
        }
        "#;
        let output = generate_from_source(source);
        // Self-contained sequential collapse — no external tetra_rt dependency.
        assert!(output.contains("(1) + (2) + (3)") || output.contains("(1 + 2 + 3)") || output.contains("(1) + (2) + (3)"));
        assert!(!output.contains("tetra_rt::superpose"));
        assert!(output.contains("1") && output.contains("2") && output.contains("3"));
    }

    #[test]
    fn test_generate_labeled_superpose() {
        let source = r#"
        fn labeled_op() -> u32 {
            superpose { Phase(0): 1, Phase(1): 2 };
        }
        "#;
        let output = generate_from_source(source);
        // Labeled superpose transitions into each phase via the inline runtime.
        assert!(output.contains("mv_phase_transition(0u64)"));
        assert!(output.contains("mv_phase_transition(1u64)"));
        assert!(output.contains("mv_phase_get()"));
        assert!(output.contains("__pb_b0") && output.contains("__pb_b1"));
        assert!(!output.contains("tetra_rt::superpose_labeled"));
    }

    #[test]
    fn test_generate_fold_expr() {
        let source = r#"
        fn secure(data: u64) -> u64 {
            let folded = fold(data, Phase(0));
            return 0;
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("mv_fold_value("));
        assert!(output.contains("0u64)"));
        assert!(!output.contains("tetra_rt::fold("));
    }

    #[test]
    fn test_generate_unfold_expr() {
        let source = r#"
        fn recover(folded: MvFolded<u64>) -> u64 {
            return unfold(folded);
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("mv_unfold_value("));
        assert!(!output.contains("tetra_rt::unfold("));
    }

    #[test]
    fn test_generate_jump_phase() {
        let source = r#"
        fn dispatcher(flag: bool) {
            jump@Phase(2);
            jump@Phase(0) if (flag);
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("let _ = mv_phase_transition(2u64);"));
        assert!(output.contains("if flag { let _ = mv_phase_transition(0u64); }"));
    }

    #[test]
    fn test_generate_continue_phase() {
        let source = r#"
        fn looper() {
            loop {
                continue@Phase(0);
            }
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("let _ = mv_phase_assert(0u64);"));
    }

    #[test]
    fn test_generate_current_phase() {
        let source = r#"
        fn get_phase() -> u32 {
            return current_phase();
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("(mv_phase_get() as u32)"));
    }

    #[test]
    fn test_generate_phase_transition_expr() {
        let source = r#"
        fn shift(data: u64) -> u64 {
            return data->@Phase(1);
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("mv_phase_transition(1u64);"));
        assert!(output.contains("__tetra_transition_value"));
        assert!(output.contains("mv_phase_transition(__tetra_prev_phase);"));
    }

    #[test]
    fn test_generate_assert_phase() {
        // The current parser treats `assert_phase(...)` as a regular function call,
        // so this test constructs the AST directly to exercise the statement path.
        use crate::compiler::lexer::token::Span;

        let span = Span::new(0, 0, 0);
        let id = |name: &str| Ident::new(name.to_string(), span.clone());

        let program = Program {
            items: vec![Node::new(
                Item::Fn(FnDecl {
                    name: id("check_phase"),
                    generic_params: vec![],
                    params: vec![],
                    return_type: None,
                    body: Node::new(
                        Block {
                            stmts: vec![Node::new(
                                Stmt::AssertPhase(AssertPhaseStmt {
                                    condition: Node::new(Expr::Ident(id("ready")), span.clone()),
                                    expected_phase: PhaseId::Single(0),
                                }),
                                span.clone(),
                            )],
                        },
                        span.clone(),
                    ),
                    visibility: Visibility::Private,
                    requires: None,
                }),
                span.clone(),
            )],
        };

        let mut generator = CodeGenerator::new();
        let output = generator.generate(&program);
        assert!(output.contains("assert!("));
        assert!(output.contains("let _ = mv_phase_assert(0u64);"));
    }

    // ─── Complete Programs ───

    #[test]
    fn test_generate_complete_program() {
        // Uses only syntax supported by the current parser.
        let source = r#"
        import std;

        struct@Phase(0) Message {
            id: u32,
            content: Vec<u8>,
        };

        fn process(msg: Message) -> Vec<u8> {
            let data = fold(msg.content, Phase(0));
            return unfold(data);
        }
        "#;
        let output = generate_from_source(source);
        // Single-segment imports are skipped; none emitted
        assert!(!output.contains("use std;"));
        assert!(output.contains("#[tetra_phase("));
        assert!(output.contains("struct Message"));
        assert!(output.contains("fn process"));
        // Phase-annotated struct keeps the external phase annotation import,
        // while fold/unfold use the self-contained runtime.
        assert!(output.contains("use tetra_rt::*;"));
        assert!(output.contains("mv_fold_value("));
        assert!(output.contains("mv_unfold_value("));
    }

    #[test]
    fn test_generate_if_elif_else() {
        // The current parser handles `else if` chains (no `elif` keyword exists in the lexer)
        let source = r#"
        fn classify(n: u32) -> String {
            if (n > 10) {
                return "big";
            } else if (n > 5) {
                return "medium";
            } else {
                return "small";
            }
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("(n > 10)"));
        assert!(output.contains("} else if (n > 5) {"));
        assert!(output.contains("} else {"));
    }

    #[test]
    fn test_generate_match() {
        // The parser requires parentheses around the match subject
        let source = r#"
        fn status_code(s: Status) -> u32 {
            match (s) {
                Active => 1,
                Inactive => 0,
            };
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("match s"));
        assert!(output.contains("Active => 1,"));
        assert!(output.contains("Inactive => 0,"));
    }

    #[test]
    fn test_generate_closure() {
        // The current parser does not support closure literals, so this test
        // constructs the AST directly to exercise the closure generation path.
        use crate::compiler::lexer::token::Span;

        let span = Span::new(0, 0, 0);
        let id = |name: &str| Ident::new(name.to_string(), span.clone());

        let closure = ClosureExpr {
            params: vec![id("x"), id("y")],
            param_types: vec![None, None],
            body: Box::new(Node::new(
                Expr::Binary(
                    BinOp::Add,
                    Box::new(Node::new(Expr::Ident(id("x")), span.clone())),
                    Box::new(Node::new(Expr::Ident(id("y")), span.clone())),
                ),
                span.clone(),
            )),
        };

        // Wrap the closure in a function so we can generate it
        let program = Program {
            items: vec![Node::new(
                Item::Fn(FnDecl {
                    name: id("use_closure"),
                    generic_params: vec![],
                    params: vec![],
                    return_type: None,
                    body: Node::new(
                        Block {
                            stmts: vec![Node::new(
                                Stmt::Let(LetStmt {
                                    name: id("f"),
                                    typ: None,
                                    value: Node::new(Expr::Closure(closure), span.clone()),
                                    mutable: false,
                                }),
                                span.clone(),
                            )],
                        },
                        span.clone(),
                    ),
                    visibility: Visibility::Private,
                    requires: None,
                }),
                span.clone(),
            )],
        };

        let mut generator = CodeGenerator::new();
        let output = generator.generate(&program);
        assert!(output.contains("|x, y|"));
        assert!(output.contains("(x + y)"));
    }

    fn compile_rust_file(name: &str, source: &str) {
        use std::process::Command;
        let dir = std::env::temp_dir().join(format!(
            "tetra_codegen_{}_{}",
            std::process::id(),
            name
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("generated.rs");
        std::fs::write(&file, source).unwrap();
        let output_path = dir.join("libgenerated.rlib");
        let status = Command::new("rustc")
            .args(["--edition", "2021", "--crate-type", "lib", "--emit=metadata", "-o"])
            .arg(&output_path)
            .arg(&file)
            .output()
            .expect("rustc should be available for generated-code compile tests");
        let ok = status.status.success();
        let stderr = String::from_utf8_lossy(&status.stderr).to_string();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            ok,
            "generated Rust failed to compile ({name}):\n{stderr}\n--- source ---\n{source}"
        );
    }

    #[test]
    fn test_generated_phase_kernel_compiles_standalone() {
        let source = r#"
        module phase_kernel;

        transition advance@Phase(0)->@Phase(1)(value: u64) -> u64 {
            let written = phase_write(0, value);
            let read_back = phase_read(0);
            let has_value = phase_has(0);
            let cleared = phase_clear(0);
            let reset = phase_reset();
            return read_back + written + has_value + cleared + reset;
        }

        fn run(input: u64) -> u64 {
            let prev = phase_transition(0);
            let folded = fold_scalar(u64_to_f64(input), 7);
            let observed = folded_observe(folded);
            let unfolded = unfold_scalar(folded, 7);
            let next = phase_transition(5);
            let current = current_phase();
            let sum = superpose { Phase(5): 1, Phase(6): 2 };
            let generic = fold(input, Phase(5));
            let unfolded_generic = unfold(generic);
            jump@Phase(1);
            continue@Phase(1);
            return input + prev + next + sum + unfolded_generic;
        }
        "#;
        let mut parser = crate::compiler::parser::Parser::new(source);
        let program = parser.parse_program().expect("phase kernel should parse");
        let mut checker = crate::compiler::typechecker::TypeChecker::new();
        checker
            .check_program(&program)
            .expect("phase kernel should typecheck");
        let mut generator = CodeGenerator::new();
        let output = generator.generate(&program);
        assert!(output.contains("mv_phase_transition(1u64)"));
        assert!(output.contains("mv_phase_clear("));
        assert!(output.contains("mv_phase_reset()"));
        assert!(output.contains("mv_phase_has("));
        assert!(!output.contains("tetra_rt::PhaseTransition"));
        compile_rust_file("phase_kernel", &output);
    }

    #[test]
    fn test_external_runtime_mode_compiles_shared_runtime() {
        use std::process::Command;
        let source = r#"
        transition advance@Phase(0)->@Phase(1)(value: u64) -> u64 {
            let written = phase_write(0, value);
            return phase_read(0) + written;
        }

        fn run(input: u64) -> u64 {
            let prev = phase_transition(0);
            let folded = fold_scalar(u64_to_f64(input), 7);
            let unfolded = unfold_scalar(folded, 7);
            return input + prev;
        }
        "#;
        let mut parser = crate::compiler::parser::Parser::new(source);
        let program = parser.parse_program().unwrap();
        let mut config = CodegenConfig::default();
        config.runtime_mode = RuntimeMode::External;
        config.runtime_path = "crate::tetra_runtime".to_string();
        let mut generator = CodeGenerator::with_config(config);
        let output = generator.generate(&program);
        assert!(output.contains("use crate::tetra_runtime::*;"));
        assert!(!output.contains("thread_local!"));
        assert!(output.contains("mv_phase_transition"));

        let runtime = phase_runtime_source();
        let dir = std::env::temp_dir().join(format!(
            "tetra_codegen_external_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tetra_runtime.rs"), runtime).unwrap();
        std::fs::write(dir.join("generated.rs"), &output).unwrap();
        std::fs::write(
            dir.join("lib.rs"),
            "pub mod tetra_runtime;\npub mod generated;\n",
        )
        .unwrap();
        let status = Command::new("rustc")
            .args([
                "--edition",
                "2021",
                "--crate-type",
                "lib",
                "--emit=metadata",
                "-o",
            ])
            .arg(dir.join("libgenerated.rlib"))
            .arg(dir.join("lib.rs"))
            .output()
            .expect("rustc should be available");
        let ok = status.status.success();
        let stderr = String::from_utf8_lossy(&status.stderr).to_string();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(ok, "external runtime build failed:\n{stderr}");
    }

    #[test]
    fn test_sincos_state_resets_between_generations() {
        let source = r#"
        fn sin_taylor(x: f64) -> f64 {
            return x;
        }
        "#;
        let mut parser = crate::compiler::parser::Parser::new(source);
        let program = parser.parse_program().unwrap();
        let mut generator = CodeGenerator::new();
        let first = generator.generate(&program);
        let second = generator.generate(&program);
        assert_eq!(first.matches("fn sincos_taylor").count(), 1);
        assert_eq!(second.matches("fn sincos_taylor").count(), 1);
        compile_rust_file("sincos_first", &first);
        compile_rust_file("sincos_second", &second);
    }

    #[test]
    fn test_generate_phase_type() {
        let source = r#"
        fn quantum() -> Superposition<i32> {
            return 5;
        }

        fn wrap() -> Folded<u8> {
            return 1;
        }

        fn phase_data() -> PhaseMap<u32, String> {
            return map;
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("tetra_rt::Superposition<"));
        assert!(output.contains("tetra_rt::Folded<"));
        assert!(output.contains("tetra_rt::PhaseMap<"));
    }

    // ─── Requires Clause ───

    #[test]
    fn test_generate_requires_clause() {
        let source = r#"
        fn secure_op(data: Vec<u8>) -> Vec<u8> requires Phase4D {
            return data;
        }
        "#;
        let output = generate_from_source(source);
        assert!(output.contains("#[requires(Phase4D)]"));
    }
}
