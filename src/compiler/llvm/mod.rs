//! Experimental optional LLVM backend.
//!
//! Lowers the supported subset of Tetra IR to textual LLVM IR, which can be
//! compiled by `clang` (or `llc` + a linker) to a native executable. The Rust
//! backend remains the default and complete path for existing programs.
//!
//! Supported subset (incremental, verified by tests):
//! - integer (`u8`..`u64`, `i8`..`i64`), `f64`, `bool`, `String` literals/params
//! - functions, calls, recursion, `let`, assignment, `return`
//! - `if`/`else`, `while`, `loop`, `break`, `continue`
//! - phase state (`phase_get`, `phase_transition`, `jump@Phase`), phase-local
//!   memory (`phase_write`/`phase_read`), `assert_phase`
//! - scalar fold/unfold (`fold_scalar`/`unfold_scalar`), labeled `superpose`
//! - `emit_u64`, `emit_str`, `emit_line`, `emit_stderr`, `exit`
//!
//! Not yet lowered: structs/enums/impls, generics, arrays/slices, tuples,
//! match, closures, method calls, multi-vector ops, HTTP runtime, generic
//! `fold`/`unfold`, and the full string/formatting stdlib. Unsupported
//! constructs return a clear error instead of silently miscompiling.

use std::collections::{BTreeSet, HashMap};

use crate::compiler::ir::*;
use crate::compiler::parser::ast::PhaseId;

#[derive(Debug, Clone, PartialEq, Eq)]
enum LlTy {
    Void,
    I1,
    Int { bits: u16, signed: bool },
    Double,
    Float,
    Ptr,
    Array {
        elem: Box<LlTy>,
        len: usize,
    },
    Struct {
        name: Option<String>,
        fields: Vec<LlTy>,
    },
}

impl LlTy {
    fn llvm(&self) -> String {
        match self {
            LlTy::Void => "void".to_string(),
            LlTy::I1 => "i1".to_string(),
            LlTy::Int { bits, .. } => format!("i{}", bits),
            LlTy::Double => "double".to_string(),
            LlTy::Float => "float".to_string(),
            LlTy::Ptr => "ptr".to_string(),
            LlTy::Array { elem, len } => format!("[{} x {}]", len, elem.llvm()),
            LlTy::Struct { fields, .. } => format!(
                "{{ {} }}",
                fields.iter().map(|f| f.llvm()).collect::<Vec<_>>().join(", ")
            ),
        }
    }

    fn default_repr(&self) -> String {
        match self {
            LlTy::Void => String::new(),
            LlTy::I1 => "false".to_string(),
            LlTy::Int { .. } => "0".to_string(),
            LlTy::Double | LlTy::Float => "0.0".to_string(),
            LlTy::Ptr => "null".to_string(),
            LlTy::Array { .. } | LlTy::Struct { .. } => "zeroinitializer".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
struct LlValue {
    ty: LlTy,
    repr: String,
    literal: bool,
}

impl LlValue {
    fn new(ty: LlTy, repr: impl Into<String>) -> Self {
        Self {
            ty,
            repr: repr.into(),
            literal: false,
        }
    }

    fn literal(ty: LlTy, repr: impl Into<String>) -> Self {
        Self {
            ty,
            repr: repr.into(),
            literal: true,
        }
    }
}

#[derive(Debug, Clone)]
struct FnSig {
    symbol: String,
    params: Vec<LlTy>,
    ret: LlTy,
}

struct ModuleEmitter {
    fn_sigs: HashMap<String, FnSig>,
    structs: HashMap<String, LlTy>,
    struct_fields: HashMap<String, Vec<String>>,
    functions: String,
    globals: String,
    next_id: u64,
    fmt_cache: HashMap<String, String>,
    need_printf: bool,
    need_dprintf: bool,
    need_exit: bool,
    need_runtime: bool,
    need_args: bool,
    need_clock: bool,
}

impl ModuleEmitter {
    fn new() -> Self {
        Self {
            fn_sigs: HashMap::new(),
            structs: HashMap::new(),
            struct_fields: HashMap::new(),
            functions: String::new(),
            globals: String::new(),
            next_id: 0,
            fmt_cache: HashMap::new(),
            need_printf: false,
            need_dprintf: false,
            need_exit: false,
            need_runtime: false,
            need_args: false,
            need_clock: false,
        }
    }

    fn new_reg(&mut self) -> String {
        let id = self.next_id;
        self.next_id += 1;
        format!("%t{}", id)
    }

    fn new_label(&mut self, prefix: &str) -> String {
        let id = self.next_id;
        self.next_id += 1;
        format!("{}_{}", prefix, id)
    }

    fn add_string_global(&mut self, bytes: &[u8]) -> String {
        let id = self.next_id;
        self.next_id += 1;
        let name = format!("@.str.{}", id);
        let mut escaped = String::new();
        for &b in bytes {
            match b {
                b'"' => escaped.push_str("\\22"),
                b'\\' => escaped.push_str("\\5C"),
                0x20..=0x7e => escaped.push(b as char),
                _ => escaped.push_str(&format!("\\{:02X}", b)),
            }
        }
        escaped.push_str("\\00");
        let len = bytes.len() + 1;
        self.globals.push_str(&format!(
            "{} = private unnamed_addr constant [{} x i8] c\"{}\"\n",
            name, len, escaped
        ));
        name
    }

    fn get_fmt(&mut self, fmt: &str) -> String {
        if let Some(existing) = self.fmt_cache.get(fmt) {
            return existing.clone();
        }
        let name = self.add_string_global(fmt.as_bytes());
        self.fmt_cache.insert(fmt.to_string(), name.clone());
        name
    }

    fn runtime_helpers(&self) -> String {
        if !self.need_runtime {
            return String::new();
        }
        r#"; ─── Minimal phase/fold runtime (matches Rust backend semantics) ───
@tetra_phase = global i64 0
@tetra_phase_mem = global [262144 x i64] zeroinitializer

define i64 @tetra_phase_get() {
entry:
  %v = load i64, ptr @tetra_phase
  ret i64 %v
}

define i64 @tetra_phase_transition(i64 %to) {
entry:
  %prev = load i64, ptr @tetra_phase
  store i64 %to, ptr @tetra_phase
  ret i64 %prev
}

define i64 @tetra_phase_index(i64 %slot) {
entry:
  %ph = call i64 @tetra_phase_get()
  %phm = and i64 %ph, 1023
  %base = mul i64 %phm, 256
  %sl = and i64 %slot, 255
  %idx = add i64 %base, %sl
  ret i64 %idx
}

define i64 @tetra_phase_write(i64 %slot, i64 %val) {
entry:
  %ph = call i64 @tetra_phase_get()
  %idx = call i64 @tetra_phase_index(i64 %slot)
  %ptr = getelementptr [262144 x i64], ptr @tetra_phase_mem, i64 0, i64 %idx
  store i64 %val, ptr %ptr
  ret i64 %ph
}

define i64 @tetra_phase_read(i64 %slot) {
entry:
  %idx = call i64 @tetra_phase_index(i64 %slot)
  %ptr = getelementptr [262144 x i64], ptr @tetra_phase_mem, i64 0, i64 %idx
  %v = load i64, ptr %ptr
  ret i64 %v
}

define i64 @tetra_phase_assert(i64 %expected) {
entry:
  %cur = call i64 @tetra_phase_get()
  %ok = icmp eq i64 %cur, %expected
  br i1 %ok, label %okb, label %fail
okb:
  ret i64 %cur
fail:
  call void @abort()
  unreachable
}

define i64 @tetra_mix64(i64 %z) {
entry:
  %a = lshr i64 %z, 30
  %b = xor i64 %z, %a
  %c = mul i64 %b, -4658895280553007687
  %d = lshr i64 %c, 27
  %e = xor i64 %c, %d
  %f = mul i64 %e, -7723592293110705685
  %g = lshr i64 %f, 31
  %h = xor i64 %f, %g
  ret i64 %h
}

define i64 @tetra_fold_scalar(double %value, i64 %key) {
entry:
  %bits = bitcast double %value to i64
  %ph = call i64 @tetra_phase_get()
  %mph = call i64 @tetra_mix64(i64 %ph)
  %k = xor i64 %key, %mph
  %mk = call i64 @tetra_mix64(i64 %k)
  %out = xor i64 %bits, %mk
  ret i64 %out
}

define double @tetra_unfold_scalar(i64 %folded, i64 %key) {
entry:
  %ph = call i64 @tetra_phase_get()
  %mph = call i64 @tetra_mix64(i64 %ph)
  %k = xor i64 %key, %mph
  %mk = call i64 @tetra_mix64(i64 %k)
  %bits = xor i64 %folded, %mk
  %out = bitcast i64 %bits to double
  ret double %out
}

define double @tetra_folded_observe(i64 %folded) {
entry:
  %m = and i64 %folded, 4503599627370495
  %o = or i64 %m, 4607182418800017408
  %out = bitcast i64 %o to double
  ret double %out
}

"#
        .to_string()
    }
}

/// Lower a Tetra IR program to LLVM IR text.
pub fn emit_llvm(program: &IrProgram) -> Result<String, String> {
    let mut m = ModuleEmitter::new();

    let raw_structs: HashMap<String, &IrStruct> = program
        .structs
        .iter()
        .map(|s| (s.name.clone(), s))
        .collect();
    let mut resolved = HashMap::new();
    for s in &program.structs {
        let mut visiting = BTreeSet::new();
        resolve_struct_layout(&s.name, &raw_structs, &mut resolved, &mut visiting)?;
    }
    for s in &program.structs {
        m.struct_fields.insert(
            s.name.clone(),
            s.fields.iter().map(|(n, _)| n.clone()).collect(),
        );
    }
    m.structs = resolved;

    for f in &program.functions {
        let params = f
            .params
            .iter()
            .map(|p| map_ir_type(&p.ty, &m.structs))
            .collect::<Result<Vec<_>, _>>()?;
        let ret = map_ir_type(&f.return_type, &m.structs)?;
        let symbol = format!("tetra_fn_{}", sanitize_name(&f.name));
        m.fn_sigs.insert(
            f.name.clone(),
            FnSig {
                symbol,
                params,
                ret,
            },
        );
    }

    for f in &program.functions {
        let sig = m
            .fn_sigs
            .get(&f.name)
            .cloned()
            .ok_or_else(|| format!("internal error: missing signature for {}", f.name))?;
        let text = emit_function(f, &sig, &mut m)?;
        m.functions.push_str(&text);
    }

    // Entry wrapper: mirrors the Rust backend's `fn main() { main_fn(); }`.
    if let Some(sig) = m.fn_sigs.get("main_fn").cloned() {
        if !sig.params.is_empty() {
            return Err("LLVM backend currently requires main_fn() with no parameters".to_string());
        }
        let mut wrapper = String::new();
        wrapper.push_str("define i32 @main(i32 %argc, ptr %argv) {\nentry:\n");
        if m.need_args {
            wrapper.push_str("  store i32 %argc, ptr @tetra_argc\n");
            wrapper.push_str("  store ptr %argv, ptr @tetra_argv\n");
        }
        if sig.ret == LlTy::Void {
            wrapper.push_str(&format!("  call void @{}()\n", sig.symbol));
        } else {
            wrapper.push_str(&format!("  %r = call {} @{}()\n", sig.ret.llvm(), sig.symbol));
        }
        wrapper.push_str("  ret i32 0\n}\n");
        m.functions.push_str(&wrapper);
    }

    let mut out = String::new();
    out.push_str("; Tetra LLVM IR (experimental optional backend)\n");
    out.push_str("source_filename = \"tetra\"\n\n");
    if m.need_printf {
        out.push_str("declare i32 @printf(ptr, ...)\n");
    }
    if m.need_dprintf {
        out.push_str("declare i32 @dprintf(i32, ptr, ...)\n");
    }
    if m.need_exit {
        out.push_str("declare void @exit(i32) noreturn\n");
    }
    if m.need_clock {
        out.push_str("declare i32 @clock_gettime(i32, ptr)\n");
    }
    if m.need_runtime {
        out.push_str("declare void @abort() noreturn\n");
    }
    if m.need_printf || m.need_dprintf || m.need_exit || m.need_runtime || m.need_clock {
        out.push('\n');
    }
    out.push_str(&m.globals);
    out.push('\n');
    if m.need_args {
        out.push_str("@tetra_argc = global i32 0\n");
        out.push_str("@tetra_argv = global ptr null\n\n");
    }
    out.push_str(&m.runtime_helpers());
    out.push_str(&m.functions);
    Ok(out)
}

fn sanitize_name(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

fn resolve_struct_layout(
    name: &str,
    raw: &HashMap<String, &IrStruct>,
    resolved: &mut HashMap<String, LlTy>,
    visiting: &mut BTreeSet<String>,
) -> Result<LlTy, String> {
    if let Some(existing) = resolved.get(name) {
        return Ok(existing.clone());
    }
    let decl = raw
        .get(name)
        .ok_or_else(|| format!("LLVM backend: unknown struct `{}`", name))?;
    if !visiting.insert(name.to_string()) {
        return Err(format!("LLVM backend: recursive struct `{}` is unsupported", name));
    }
    let mut fields = Vec::new();
    for (_, ty) in &decl.fields {
        let ll = match ty {
            IrType::Named(n) if raw.contains_key(n) => {
                resolve_struct_layout(n, raw, resolved, visiting)?
            }
            other => map_ir_type(other, resolved)?,
        };
        fields.push(ll);
    }
    visiting.remove(name);
    let ty = LlTy::Struct {
        name: Some(name.to_string()),
        fields,
    };
    resolved.insert(name.to_string(), ty.clone());
    Ok(ty)
}

fn map_ir_type(ty: &IrType, structs: &HashMap<String, LlTy>) -> Result<LlTy, String> {
    match ty {
        IrType::Unit => Ok(LlTy::Void),
        IrType::Bool => Ok(LlTy::I1),
        IrType::Int { signed, bits } => Ok(LlTy::Int {
            bits: *bits,
            signed: *signed,
        }),
        IrType::Float { bits: 64 } => Ok(LlTy::Double),
        IrType::Float { bits: 32 } => Ok(LlTy::Float),
        IrType::Float { bits } => Err(format!("LLVM backend: unsupported float width {}", bits)),
        IrType::String => Ok(LlTy::Ptr),
        IrType::Named(name) => structs
            .get(name)
            .cloned()
            .ok_or_else(|| format!("LLVM backend: unsupported type `{}`", name)),
        IrType::Tuple(items) => {
            let mut fields = Vec::new();
            for item in items {
                fields.push(map_ir_type(item, structs)?);
            }
            Ok(LlTy::Struct { name: None, fields })
        }
        IrType::Array { inner, len } => Ok(LlTy::Array {
            elem: Box::new(map_ir_type(inner, structs)?),
            len: *len,
        }),
        IrType::Phase { inner, .. } => map_ir_type(inner, structs),
        IrType::Folded(inner) => Ok(LlTy::Struct {
            name: None,
            fields: vec![
                map_ir_type(inner, structs)?,
                LlTy::Int { bits: 64, signed: false },
            ],
        }),
        other => Err(format!(
            "LLVM backend: unsupported type {:?} (Rust backend remains available)",
            other
        )),
    }
}

fn emit_function(f: &IrFunction, sig: &FnSig, m: &mut ModuleEmitter) -> Result<String, String> {
    let mut fb = FunctionBuilder::new(m, sig.ret.clone());
    fb.scopes.push(HashMap::new());
    for (i, (param, ty)) in f.params.iter().zip(sig.params.iter()).enumerate() {
        let arg_name = format!("%arg{}", i);
        let slot = fb.alloc_slot(&param.name, ty.clone())?;
        fb.entry_init.push_str(&format!(
            "  store {} {}, ptr {}\n",
            ty.llvm(),
            arg_name,
            slot.ptr
        ));
        if let Some(scope) = fb.scopes.last_mut() {
            scope.insert(param.name.clone(), slot);
        }
    }
    fb.emit_block(&f.body)?;
    if !fb.terminated {
        if fb.ret_ty == LlTy::Void {
            fb.emit("ret void");
        } else {
            fb.emit(&format!(
                "ret {} {}",
                fb.ret_ty.llvm(),
                fb.ret_ty.default_repr()
            ));
        }
    }

    let params = f
        .params
        .iter()
        .zip(sig.params.iter())
        .enumerate()
        .map(|(i, (_, ty))| format!("{} %arg{}", ty.llvm(), i))
        .collect::<Vec<_>>()
        .join(", ");
    let mut out = String::new();
    out.push_str(&format!(
        "define {} @{}({}) {{\nentry:\n",
        sig.ret.llvm(),
        sig.symbol,
        params
    ));
    out.push_str(&fb.allocas);
    out.push_str(&fb.entry_init);
    out.push_str(&fb.body);
    out.push_str("}\n\n");
    Ok(out)
}

#[derive(Clone)]
struct VarSlot {
    ty: LlTy,
    ptr: String,
}

struct FunctionBuilder<'a> {
    m: &'a mut ModuleEmitter,
    body: String,
    allocas: String,
    entry_init: String,
    scopes: Vec<HashMap<String, VarSlot>>,
    loops: Vec<(String, String)>,
    ret_ty: LlTy,
    terminated: bool,
}

impl<'a> FunctionBuilder<'a> {
    fn new(m: &'a mut ModuleEmitter, ret_ty: LlTy) -> Self {
        Self {
            m,
            body: String::new(),
            allocas: String::new(),
            entry_init: String::new(),
            scopes: Vec::new(),
            loops: Vec::new(),
            ret_ty,
            terminated: false,
        }
    }

    fn emit(&mut self, line: &str) {
        self.body.push_str("  ");
        self.body.push_str(line);
        self.body.push('\n');
    }

    fn emit_label(&mut self, label: &str) {
        self.body.push_str(label);
        self.body.push_str(":\n");
    }

    fn new_reg(&mut self) -> String {
        self.m.new_reg()
    }

    fn new_label(&mut self, prefix: &str) -> String {
        self.m.new_label(prefix)
    }

    fn lookup(&self, name: &str) -> Option<VarSlot> {
        for scope in self.scopes.iter().rev() {
            if let Some(slot) = scope.get(name) {
                return Some(slot.clone());
            }
        }
        None
    }

    fn alloc_slot(&mut self, name: &str, ty: LlTy) -> Result<VarSlot, String> {
        let _ = name;
        let ptr = self.new_reg();
        self.allocas
            .push_str(&format!("  {} = alloca {}\n", ptr, ty.llvm()));
        Ok(VarSlot { ty, ptr })
    }

    fn emit_block(&mut self, stmts: &[IrStmt]) -> Result<(), String> {
        self.scopes.push(HashMap::new());
        for stmt in stmts {
            if self.terminated {
                break;
            }
            self.emit_stmt(stmt)?;
        }
        self.scopes.pop();
        Ok(())
    }

    fn emit_stmt(&mut self, stmt: &IrStmt) -> Result<(), String> {
        match stmt {
            IrStmt::Let {
                name,
                mutable: _,
                ty,
                value,
            } => {
                let val = self.eval_expr(value)?;
                let target_ty = match ty {
                    Some(t) => map_ir_type(t, &self.m.structs)?,
                    None => val.ty.clone(),
                };
                let val = self.coerce(val, &target_ty)?;
                let slot = self.alloc_slot(name, target_ty.clone())?;
                if matches!(target_ty, LlTy::Array { .. }) {
                    self.emit_array_copy(&target_ty, &slot.ptr, &val.repr)?;
                } else {
                    self.emit(&format!(
                        "store {} {}, ptr {}",
                        target_ty.llvm(),
                        val.repr,
                        slot.ptr
                    ));
                }
                if let Some(scope) = self.scopes.last_mut() {
                    scope.insert(name.clone(), slot);
                }
            }
            IrStmt::Assign { target, value } => {
                let val = self.eval_expr(value)?;
                match target {
                    IrExpr::Variable(name) => {
                        let slot = self
                            .lookup(name)
                            .ok_or_else(|| format!("LLVM backend: undefined variable `{}`", name))?;
                        let val = self.coerce(val, &slot.ty)?;
                        if matches!(slot.ty, LlTy::Array { .. }) {
                            self.emit_array_copy(&slot.ty, &slot.ptr, &val.repr)?;
                        } else {
                            self.emit(&format!(
                                "store {} {}, ptr {}",
                                slot.ty.llvm(),
                                val.repr,
                                slot.ptr
                            ));
                        }
                    }
                    IrExpr::Index { object, index } => {
                        let obj = self.eval_expr(object)?;
                        let (elem_ty, len) = match &obj.ty {
                            LlTy::Array { elem, len } => ((**elem).clone(), *len),
                            _ => {
                                return Err("LLVM backend: indexed assignment on non-array"
                                    .to_string())
                            }
                        };
                        let idx = self.eval_expr(index)?;
                        let idx = self.coerce(idx, &LlTy::Int { bits: 64, signed: false })?;
                        let val = self.coerce(val, &elem_ty)?;
                        let ptr = self.new_reg();
                        self.emit(&format!(
                            "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                            ptr,
                            len,
                            elem_ty.llvm(),
                            obj.repr,
                            idx.repr
                        ));
                        self.emit(&format!(
                            "store {} {}, ptr {}",
                            elem_ty.llvm(),
                            val.repr,
                            ptr
                        ));
                    }
                    _ => {
                        return Err("LLVM backend: assignment to non-variable target is unsupported"
                            .to_string())
                    }
                }
            }
            IrStmt::Expr(e) => {
                let _ = self.eval_expr(e)?;
            }
            IrStmt::Return(expr) => {
                match expr {
                    Some(e) => {
                        let val = self.eval_expr(e)?;
                        let ret_ty = self.ret_ty.clone();
                        let val = self.coerce(val, &ret_ty)?;
                        self.emit(&format!("ret {} {}", self.ret_ty.llvm(), val.repr));
                    }
                    None => {
                        if self.ret_ty == LlTy::Void {
                            self.emit("ret void");
                        } else {
                            self.emit(&format!(
                                "ret {} {}",
                                self.ret_ty.llvm(),
                                self.ret_ty.default_repr()
                            ));
                        }
                    }
                }
                self.terminated = true;
            }
            IrStmt::Break => {
                let target = self
                    .loops
                    .last()
                    .map(|(_, exit)| exit.clone())
                    .ok_or_else(|| "LLVM backend: break outside loop".to_string())?;
                self.emit(&format!("br label %{}", target));
                self.terminated = true;
            }
            IrStmt::Continue => {
                let target = self
                    .loops
                    .last()
                    .map(|(cont, _)| cont.clone())
                    .ok_or_else(|| "LLVM backend: continue outside loop".to_string())?;
                self.emit(&format!("br label %{}", target));
                self.terminated = true;
            }
            IrStmt::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let cond = self.eval_expr(condition)?;
                let cond = self.coerce(cond, &LlTy::I1)?;
                let then_l = self.new_label("if_then");
                let else_l = self.new_label("if_else");
                let merge_l = self.new_label("if_merge");
                self.emit(&format!(
                    "br i1 {}, label %{}, label %{}",
                    cond.repr, then_l, else_l
                ));
                self.terminated = true;

                self.emit_label(&then_l);
                self.terminated = false;
                self.emit_block(then_branch)?;
                if !self.terminated {
                    self.emit(&format!("br label %{}", merge_l));
                }

                self.emit_label(&else_l);
                self.terminated = false;
                self.emit_block(else_branch)?;
                if !self.terminated {
                    self.emit(&format!("br label %{}", merge_l));
                }

                self.emit_label(&merge_l);
                self.terminated = false;
            }
            IrStmt::While { condition, body } => {
                let cond_l = self.new_label("while_cond");
                let body_l = self.new_label("while_body");
                let exit_l = self.new_label("while_exit");
                self.emit(&format!("br label %{}", cond_l));
                self.terminated = true;

                self.emit_label(&cond_l);
                self.terminated = false;
                let cond = self.eval_expr(condition)?;
                let cond = self.coerce(cond, &LlTy::I1)?;
                self.emit(&format!(
                    "br i1 {}, label %{}, label %{}",
                    cond.repr, body_l, exit_l
                ));
                self.terminated = true;

                self.emit_label(&body_l);
                self.terminated = false;
                self.loops.push((cond_l.clone(), exit_l.clone()));
                self.emit_block(body)?;
                self.loops.pop();
                if !self.terminated {
                    self.emit(&format!("br label %{}", cond_l));
                }

                self.emit_label(&exit_l);
                self.terminated = false;
            }
            IrStmt::Loop(body) => {
                let body_l = self.new_label("loop_body");
                let exit_l = self.new_label("loop_exit");
                self.emit(&format!("br label %{}", body_l));
                self.terminated = true;

                self.emit_label(&body_l);
                self.terminated = false;
                self.loops.push((body_l.clone(), exit_l.clone()));
                self.emit_block(body)?;
                self.loops.pop();
                if !self.terminated {
                    self.emit(&format!("br label %{}", body_l));
                }

                self.emit_label(&exit_l);
                self.terminated = false;
            }
            IrStmt::For { var, iter, body } => {
                let iterable = self.eval_expr(iter)?;
                let (elem_ty, len) = match &iterable.ty {
                    LlTy::Array { elem, len } => ((**elem).clone(), *len),
                    _ => {
                        return Err(format!(
                            "LLVM backend: for-loop requires an array, got {}",
                            iterable.ty.llvm()
                        ))
                    }
                };
                let idx_ptr = self.new_reg();
                self.allocas
                    .push_str(&format!("  {} = alloca i64\n", idx_ptr));
                self.emit(&format!("store i64 0, ptr {}", idx_ptr));
                let cond_l = self.new_label("for_cond");
                let body_l = self.new_label("for_body");
                let inc_l = self.new_label("for_inc");
                let exit_l = self.new_label("for_exit");
                self.emit(&format!("br label %{}", cond_l));
                self.terminated = true;

                self.emit_label(&cond_l);
                self.terminated = false;
                let idx = self.new_reg();
                self.emit(&format!("{} = load i64, ptr {}", idx, idx_ptr));
                let cmp = self.new_reg();
                self.emit(&format!("{} = icmp ult i64 {}, {}", cmp, idx, len));
                self.emit(&format!(
                    "br i1 {}, label %{}, label %{}",
                    cmp, body_l, exit_l
                ));
                self.terminated = true;

                self.emit_label(&body_l);
                self.terminated = false;
                let idx_b = self.new_reg();
                self.emit(&format!("{} = load i64, ptr {}", idx_b, idx_ptr));
                let ptr = self.new_reg();
                self.emit(&format!(
                    "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                    ptr,
                    len,
                    elem_ty.llvm(),
                    iterable.repr,
                    idx_b
                ));
                let elem_val = self.new_reg();
                self.emit(&format!(
                    "{} = load {}, ptr {}",
                    elem_val,
                    elem_ty.llvm(),
                    ptr
                ));
                let slot = self.alloc_slot(var, elem_ty.clone())?;
                self.emit(&format!(
                    "store {} {}, ptr {}",
                    elem_ty.llvm(),
                    elem_val,
                    slot.ptr
                ));
                self.scopes.push(HashMap::new());
                if let Some(scope) = self.scopes.last_mut() {
                    scope.insert(var.clone(), slot);
                }
                self.loops.push((inc_l.clone(), exit_l.clone()));
                self.emit_block(body)?;
                self.loops.pop();
                self.scopes.pop();
                if !self.terminated {
                    self.emit(&format!("br label %{}", inc_l));
                }

                self.emit_label(&inc_l);
                self.terminated = false;
                let idx_i = self.new_reg();
                self.emit(&format!("{} = load i64, ptr {}", idx_i, idx_ptr));
                let next = self.new_reg();
                self.emit(&format!("{} = add i64 {}, 1", next, idx_i));
                self.emit(&format!("store i64 {}, ptr {}", next, idx_ptr));
                self.emit(&format!("br label %{}", cond_l));

                self.emit_label(&exit_l);
                self.terminated = false;
            }
            IrStmt::FoldPhase { source, .. } => {
                // Generic phase binding is a type-level wrapper; evaluate for
                // side effects, matching `let _ = mv_fold_value(...)`.
                let _ = self.eval_expr(source)?;
            }
            IrStmt::UnfoldPhase { .. } => {
                return Err(
                    "LLVM backend: generic unfold_phase statement is not yet supported; use unfold_scalar"
                        .to_string(),
                )
            }
            IrStmt::JumpPhase {
                target_phase,
                condition,
            } => {
                let target = phase_id_u64(target_phase).to_string();
                if let Some(cond) = condition {
                    let cond = self.eval_expr(cond)?;
                    let cond = self.coerce(cond, &LlTy::I1)?;
                    let then_l = self.new_label("jump_then");
                    let merge_l = self.new_label("jump_merge");
                    self.emit(&format!(
                        "br i1 {}, label %{}, label %{}",
                        cond.repr, then_l, merge_l
                    ));
                    self.terminated = true;
                    self.emit_label(&then_l);
                    self.terminated = false;
                    self.call_phase_transition_literal(&target)?;
                    self.emit(&format!("br label %{}", merge_l));
                    self.emit_label(&merge_l);
                    self.terminated = false;
                } else {
                    self.call_phase_transition_literal(&target)?;
                }
            }
            IrStmt::ContinuePhase { target_phase } => {
                let target = phase_id_u64(target_phase);
                self.m.need_runtime = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_assert(i64 {})",
                    r, target
                ));
            }
            IrStmt::AssertPhase {
                condition,
                expected_phase,
            } => {
                let cond = self.eval_expr(condition)?;
                let cond = self.coerce(cond, &LlTy::I1)?;
                let ok_l = self.new_label("assert_ok");
                let fail_l = self.new_label("assert_fail");
                self.emit(&format!(
                    "br i1 {}, label %{}, label %{}",
                    cond.repr, ok_l, fail_l
                ));
                self.terminated = true;
                self.emit_label(&fail_l);
                self.m.need_runtime = true;
                self.emit("call void @abort()");
                self.emit("unreachable");
                self.emit_label(&ok_l);
                self.terminated = false;
                let target = phase_id_u64(expected_phase);
                self.m.need_runtime = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_assert(i64 {})",
                    r, target
                ));
            }
        }
        Ok(())
    }

    fn call_phase_transition_literal(&mut self, target: &str) -> Result<(), String> {
        self.m.need_runtime = true;
        let r = self.new_reg();
        self.emit(&format!(
            "{} = call i64 @tetra_phase_transition(i64 {})",
            r, target
        ));
        Ok(())
    }

    fn emit_array_copy(&mut self, ty: &LlTy, dst: &str, src: &str) -> Result<(), String> {
        let (elem, len) = match ty {
            LlTy::Array { elem, len } => ((**elem).clone(), *len),
            _ => return Err("internal: emit_array_copy on non-array".to_string()),
        };
        for i in 0..len {
            let sp = self.new_reg();
            self.emit(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                sp,
                len,
                elem.llvm(),
                src,
                i
            ));
            let v = self.new_reg();
            self.emit(&format!(
                "{} = load {}, ptr {}",
                v,
                elem.llvm(),
                sp
            ));
            let dp = self.new_reg();
            self.emit(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                dp,
                len,
                elem.llvm(),
                dst,
                i
            ));
            self.emit(&format!(
                "store {} {}, ptr {}",
                elem.llvm(),
                v,
                dp
            ));
        }
        Ok(())
    }

    fn coerce(&mut self, value: LlValue, target: &LlTy) -> Result<LlValue, String> {
        if value.ty == *target {
            return Ok(LlValue {
                ty: target.clone(),
                repr: value.repr,
                literal: value.literal,
            });
        }
        let vty = value.ty.clone();
        match (&vty, target) {
            (
                LlTy::Int {
                    signed,
                    bits: src_bits,
                },
                LlTy::Int {
                    bits: dst_bits, ..
                },
            ) => {
                if src_bits == dst_bits {
                    return Ok(LlValue::new(target.clone(), value.repr));
                }
                let r = self.new_reg();
                let op = if dst_bits > src_bits {
                    if *signed { "sext" } else { "zext" }
                } else {
                    "trunc"
                };
                self.emit(&format!(
                    "{} = {} {} {} to i{}",
                    r, op, vty.llvm(), value.repr, dst_bits
                ));
                Ok(LlValue::new(target.clone(), r))
            }
            (LlTy::Int { signed, .. }, LlTy::Double) => {
                let r = self.new_reg();
                let op = if *signed { "sitofp" } else { "uitofp" };
                self.emit(&format!(
                    "{} = {} {} {} to double",
                    r, op, vty.llvm(), value.repr
                ));
                Ok(LlValue::new(target.clone(), r))
            }
            (LlTy::Int { signed, .. }, LlTy::Float) => {
                let r = self.new_reg();
                let op = if *signed { "sitofp" } else { "uitofp" };
                self.emit(&format!(
                    "{} = {} {} {} to float",
                    r, op, vty.llvm(), value.repr
                ));
                Ok(LlValue::new(target.clone(), r))
            }
            (LlTy::Float, LlTy::Double) => {
                let r = self.new_reg();
                self.emit(&format!("{} = fpext float {} to double", r, value.repr));
                Ok(LlValue::new(target.clone(), r))
            }
            (LlTy::Double, LlTy::Float) => {
                let r = self.new_reg();
                self.emit(&format!("{} = fptrunc double {} to float", r, value.repr));
                Ok(LlValue::new(target.clone(), r))
            }
            (LlTy::I1, LlTy::Int { bits, .. }) => {
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = zext i1 {} to i{}",
                    r, value.repr, bits
                ));
                Ok(LlValue::new(target.clone(), r))
            }
            (LlTy::Int { .. }, LlTy::I1) => {
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = icmp ne {} {}, 0",
                    r,
                    vty.llvm(),
                    value.repr
                ));
                Ok(LlValue::new(LlTy::I1, r))
            }
            _ => Err(format!(
                "LLVM backend: cannot coerce {} to {}",
                vty.llvm(),
                target.llvm()
            )),
        }
    }

    fn unify(&mut self, left: LlValue, right: LlValue) -> Result<(LlValue, LlValue), String> {
        if left.ty == right.ty {
            return Ok((left, right));
        }
        if left.literal && !right.literal {
            let l = self.coerce(left, &right.ty)?;
            return Ok((l, right));
        }
        if right.literal && !left.literal {
            let r = self.coerce(right, &left.ty)?;
            return Ok((left, r));
        }
        match (&left.ty, &right.ty) {
            (
                LlTy::Int {
                    bits: lb,
                    signed: ls,
                },
                LlTy::Int {
                    bits: rb,
                    signed: rs,
                },
            ) => {
                let bits = (*lb).max(*rb);
                // Prefer unsigned when widths match and one side is unsigned
                // (covers `u64` mixed with default integer literals).
                let signed = if lb == rb { *ls && *rs } else if *lb > *rb { *ls } else { *rs };
                let target = LlTy::Int { bits, signed };
                let l = self.coerce(left, &target)?;
                let r = self.coerce(right, &target)?;
                Ok((l, r))
            }
            (LlTy::Double, _) => {
                let r = self.coerce(right, &LlTy::Double)?;
                Ok((left, r))
            }
            (_, LlTy::Double) => {
                let l = self.coerce(left, &LlTy::Double)?;
                Ok((l, right))
            }
            (LlTy::Float, _) => {
                let r = self.coerce(right, &LlTy::Float)?;
                Ok((left, r))
            }
            (_, LlTy::Float) => {
                let l = self.coerce(left, &LlTy::Float)?;
                Ok((l, right))
            }
            _ => Err(format!(
                "LLVM backend: incompatible operand types {} and {}",
                left.ty.llvm(),
                right.ty.llvm()
            )),
        }
    }

    fn eval_expr(&mut self, expr: &IrExpr) -> Result<LlValue, String> {
        match expr {
            IrExpr::Literal(lit) => self.eval_literal(lit),
            IrExpr::Variable(name) => {
                let slot = self
                    .lookup(name)
                    .ok_or_else(|| format!("LLVM backend: undefined variable `{}`", name))?;
                if matches!(slot.ty, LlTy::Array { .. }) {
                    return Ok(LlValue::new(slot.ty, slot.ptr));
                }
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = load {}, ptr {}",
                    r,
                    slot.ty.llvm(),
                    slot.ptr
                ));
                Ok(LlValue::new(slot.ty, r))
            }
            IrExpr::Unary { op, expr } => {
                let v = self.eval_expr(expr)?;
                let r = self.new_reg();
                match (op, &v.ty) {
                    (IrUnOp::Not, LlTy::I1) => {
                        self.emit(&format!("{} = xor i1 {}, true", r, v.repr));
                        Ok(LlValue::new(LlTy::I1, r))
                    }
                    (IrUnOp::Neg, LlTy::Int { .. }) => {
                        self.emit(&format!(
                            "{} = sub {} 0, {}",
                            r,
                            v.ty.llvm(),
                            v.repr
                        ));
                        Ok(LlValue::new(v.ty, r))
                    }
                    (IrUnOp::Neg, LlTy::Double) => {
                        self.emit(&format!("{} = fneg double {}", r, v.repr));
                        Ok(LlValue::new(LlTy::Double, r))
                    }
                    (IrUnOp::Neg, LlTy::Float) => {
                        self.emit(&format!("{} = fneg float {}", r, v.repr));
                        Ok(LlValue::new(LlTy::Float, r))
                    }
                    _ => Err(format!(
                        "LLVM backend: unsupported unary {:?} on {}",
                        op,
                        v.ty.llvm()
                    )),
                }
            }
            IrExpr::Binary { op, left, right } => self.eval_binary(*op, left, right),
            IrExpr::Call { function, args } => self.eval_call(function, args),
            IrExpr::CurrentPhase => {
                self.m.need_runtime = true;
                let r = self.new_reg();
                self.emit(&format!("{} = call i64 @tetra_phase_get()", r));
                Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, r))
            }
            IrExpr::PhaseTransition { target_phase, target } => {
                self.m.need_runtime = true;
                let target_val = match target_phase {
                    Some(p) => LlValue::literal(
                        LlTy::Int { bits: 64, signed: false },
                        phase_id_u64(p).to_string(),
                    ),
                    None => self.eval_expr(target)?,
                };
                let target_val = self.coerce(target_val, &LlTy::Int { bits: 64, signed: false })?;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_transition(i64 {})",
                    r, target_val.repr
                ));
                Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, r))
            }
            IrExpr::Transition { value, target_phase } => {
                self.m.need_runtime = true;
                let prev = self.new_reg();
                self.emit(&format!("{} = call i64 @tetra_phase_get()", prev));
                let tr = self.new_reg();
                let target = phase_id_u64(target_phase);
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_transition(i64 {})",
                    tr, target
                ));
                let v = self.eval_expr(value)?;
                let restore = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_transition(i64 {})",
                    restore, prev
                ));
                Ok(v)
            }
            IrExpr::MemoryRead { space, address } => {
                if *space != MemorySpace::PhaseLocal {
                    return Err("LLVM backend: only phase-local memory is supported".to_string());
                }
                self.m.need_runtime = true;
                let addr = self.eval_expr(address)?;
                let addr = self.coerce(addr, &LlTy::Int { bits: 64, signed: false })?;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_read(i64 {})",
                    r, addr.repr
                ));
                Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, r))
            }
            IrExpr::MemoryWrite { space, address, value } => {
                if *space != MemorySpace::PhaseLocal {
                    return Err("LLVM backend: only phase-local memory is supported".to_string());
                }
                self.m.need_runtime = true;
                let addr = self.eval_expr(address)?;
                let addr = self.coerce(addr, &LlTy::Int { bits: 64, signed: false })?;
                let val = self.eval_expr(value)?;
                let val = self.coerce(val, &LlTy::Int { bits: 64, signed: false })?;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_write(i64 {}, i64 {})",
                    r, addr.repr, val.repr
                ));
                Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, r))
            }
            IrExpr::Fold {
                value,
                target_phase,
                key,
            } => {
                if let Some(key) = key {
                    self.m.need_runtime = true;
                    let v = self.eval_expr(value)?;
                    let v = self.coerce(v, &LlTy::Double)?;
                    let k = self.eval_expr(key)?;
                    let k = self.coerce(k, &LlTy::Int { bits: 64, signed: false })?;
                    let r = self.new_reg();
                    self.emit(&format!(
                        "{} = call i64 @tetra_fold_scalar(double {}, i64 {})",
                        r, v.repr, k.repr
                    ));
                    return Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, r));
                }
                let phase = target_phase.as_ref().ok_or_else(|| {
                    "LLVM backend: fold requires a target phase".to_string()
                })?;
                let v = self.eval_expr(value)?;
                if v.ty == LlTy::Void {
                    return Err("LLVM backend: cannot fold a unit value".to_string());
                }
                let ty = LlTy::Struct {
                    name: None,
                    fields: vec![v.ty.clone(), LlTy::Int { bits: 64, signed: false }],
                };
                let r0 = self.new_reg();
                self.emit(&format!(
                    "{} = insertvalue {} undef, {} {}, 0",
                    r0,
                    ty.llvm(),
                    v.ty.llvm(),
                    v.repr
                ));
                let r1 = self.new_reg();
                self.emit(&format!(
                    "{} = insertvalue {} {}, i64 {}, 1",
                    r1,
                    ty.llvm(),
                    r0,
                    phase_id_u64(phase)
                ));
                Ok(LlValue::new(ty, r1))
            }
            IrExpr::Unfold { folded, key } => {
                if let Some(key) = key {
                    self.m.need_runtime = true;
                    let f = self.eval_expr(folded)?;
                    let f = self.coerce(f, &LlTy::Int { bits: 64, signed: false })?;
                    let k = self.eval_expr(key)?;
                    let k = self.coerce(k, &LlTy::Int { bits: 64, signed: false })?;
                    let r = self.new_reg();
                    self.emit(&format!(
                        "{} = call double @tetra_unfold_scalar(i64 {}, i64 {})",
                        r, f.repr, k.repr
                    ));
                    return Ok(LlValue::new(LlTy::Double, r));
                }
                let f = self.eval_expr(folded)?;
                let inner = match &f.ty {
                    LlTy::Struct { fields, .. } if fields.len() == 2 => fields[0].clone(),
                    _ => {
                        return Err(format!(
                            "LLVM backend: cannot unfold non-folded value of type {}",
                            f.ty.llvm()
                        ))
                    }
                };
                let bound = self.new_reg();
                self.emit(&format!(
                    "{} = extractvalue {} {}, 1",
                    bound,
                    f.ty.llvm(),
                    f.repr
                ));
                self.m.need_runtime = true;
                let cur = self.new_reg();
                self.emit(&format!("{} = call i64 @tetra_phase_get()", cur));
                let ok = self.new_reg();
                self.emit(&format!(
                    "{} = icmp eq i64 {}, {}",
                    ok, cur, bound
                ));
                let ok_l = self.new_label("unfold_ok");
                let fail_l = self.new_label("unfold_fail");
                self.emit(&format!(
                    "br i1 {}, label %{}, label %{}",
                    ok, ok_l, fail_l
                ));
                self.terminated = true;
                self.emit_label(&fail_l);
                self.emit("call void @abort()");
                self.emit("unreachable");
                self.emit_label(&ok_l);
                self.terminated = false;
                let val = self.new_reg();
                self.emit(&format!(
                    "{} = extractvalue {} {}, 0",
                    val,
                    f.ty.llvm(),
                    f.repr
                ));
                Ok(LlValue::new(inner, val))
            }
            IrExpr::Superpose { branches } => self.eval_superpose(branches),
            IrExpr::If {
                condition,
                then_expr,
                else_expr,
            } => {
                let cond = self.eval_expr(condition)?;
                let cond = self.coerce(cond, &LlTy::I1)?;
                let then_ty = self.infer_expr_type(then_expr)?;
                let else_ty = self.infer_expr_type(else_expr)?;
                let result_ty = merge_ll_types(&then_ty, &else_ty)?;
                if result_ty == LlTy::Void {
                    return Err("LLVM backend: if-expression returning unit is unsupported"
                        .to_string());
                }
                let res_ptr = self.new_reg();
                self.allocas.push_str(&format!(
                    "  {} = alloca {}\n",
                    res_ptr,
                    result_ty.llvm()
                ));
                let then_l = self.new_label("ifexpr_then");
                let else_l = self.new_label("ifexpr_else");
                let merge_l = self.new_label("ifexpr_merge");
                self.emit(&format!(
                    "br i1 {}, label %{}, label %{}",
                    cond.repr, then_l, else_l
                ));
                self.terminated = true;

                self.emit_label(&then_l);
                self.terminated = false;
                let tv = self.eval_expr(then_expr)?;
                let tv = self.coerce(tv, &result_ty)?;
                self.emit(&format!(
                    "store {} {}, ptr {}",
                    result_ty.llvm(),
                    tv.repr,
                    res_ptr
                ));
                self.emit(&format!("br label %{}", merge_l));

                self.emit_label(&else_l);
                self.terminated = false;
                let ev = self.eval_expr(else_expr)?;
                let ev = self.coerce(ev, &result_ty)?;
                self.emit(&format!(
                    "store {} {}, ptr {}",
                    result_ty.llvm(),
                    ev.repr,
                    res_ptr
                ));
                self.emit(&format!("br label %{}", merge_l));

                self.emit_label(&merge_l);
                self.terminated = false;
                let out = self.new_reg();
                self.emit(&format!(
                    "{} = load {}, ptr {}",
                    out,
                    result_ty.llvm(),
                    res_ptr
                ));
                Ok(LlValue::new(result_ty, out))
            }
            IrExpr::Tuple(items) => {
                if items.is_empty() {
                    return Err("LLVM backend: empty tuples are not yet supported".to_string());
                }
                let mut vals = Vec::new();
                for item in items {
                    vals.push(self.eval_expr(item)?);
                }
                let fields: Vec<LlTy> = vals.iter().map(|v| v.ty.clone()).collect();
                let ty = LlTy::Struct { name: None, fields };
                let mut agg = "undef".to_string();
                for (i, v) in vals.iter().enumerate() {
                    let r = self.new_reg();
                    self.emit(&format!(
                        "{} = insertvalue {} {}, {} {}, {}",
                        r,
                        ty.llvm(),
                        agg,
                        v.ty.llvm(),
                        v.repr,
                        i
                    ));
                    agg = r;
                }
                Ok(LlValue::new(ty, agg))
            }
            IrExpr::TupleFieldAccess { object, index } => {
                let obj = self.eval_expr(object)?;
                let fields = match &obj.ty {
                    LlTy::Struct { fields, .. } => fields.clone(),
                    _ => {
                        return Err(format!(
                            "LLVM backend: tuple field access on {}",
                            obj.ty.llvm()
                        ))
                    }
                };
                let field_ty = fields.get(*index).cloned().ok_or_else(|| {
                    format!("LLVM backend: tuple index {} out of bounds", index)
                })?;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = extractvalue {} {}, {}",
                    r,
                    obj.ty.llvm(),
                    obj.repr,
                    index
                ));
                Ok(LlValue::new(field_ty, r))
            }
            IrExpr::StructLiteral { name, fields } => {
                let layout = self
                    .m
                    .structs
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("LLVM backend: unknown struct `{}`", name))?;
                let order = self
                    .m
                    .struct_fields
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("LLVM backend: unknown struct `{}`", name))?;
                let field_tys = match &layout {
                    LlTy::Struct { fields, .. } => fields.clone(),
                    _ => unreachable!(),
                };
                let mut provided = HashMap::new();
                for (fname, fexpr) in fields {
                    provided.insert(fname.clone(), self.eval_expr(fexpr)?);
                }
                let mut agg = "undef".to_string();
                for (i, fname) in order.iter().enumerate() {
                    let val = provided.get(fname).cloned().ok_or_else(|| {
                        format!("LLVM backend: missing field `{}` in struct `{}`", fname, name)
                    })?;
                    let val = self.coerce(val, &field_tys[i])?;
                    let r = self.new_reg();
                    self.emit(&format!(
                        "{} = insertvalue {} {}, {} {}, {}",
                        r,
                        layout.llvm(),
                        agg,
                        field_tys[i].llvm(),
                        val.repr,
                        i
                    ));
                    agg = r;
                }
                Ok(LlValue::new(layout, agg))
            }
            IrExpr::FieldAccess { object, field } => {
                let obj = self.eval_expr(object)?;
                let (sname, fields) = match &obj.ty {
                    LlTy::Struct {
                        name: Some(n),
                        fields,
                    } => (n.clone(), fields.clone()),
                    _ => {
                        return Err(format!(
                            "LLVM backend: field access `.{}` on {}",
                            field,
                            obj.ty.llvm()
                        ))
                    }
                };
                let order = self
                    .m
                    .struct_fields
                    .get(&sname)
                    .cloned()
                    .ok_or_else(|| format!("LLVM backend: unknown struct `{}`", sname))?;
                let idx = order
                    .iter()
                    .position(|n| n == field)
                    .ok_or_else(|| format!("LLVM backend: unknown field `{}` on `{}`", field, sname))?;
                let field_ty = fields[idx].clone();
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = extractvalue {} {}, {}",
                    r,
                    obj.ty.llvm(),
                    obj.repr,
                    idx
                ));
                Ok(LlValue::new(field_ty, r))
            }
            IrExpr::Array(items) => {
                if items.is_empty() {
                    return Err("LLVM backend: empty array literals are not yet supported"
                        .to_string());
                }
                let mut vals = Vec::new();
                for item in items {
                    vals.push(self.eval_expr(item)?);
                }
                let mut elem_ty = vals[0].ty.clone();
                for v in vals.iter().skip(1) {
                    elem_ty = merge_ll_types(&elem_ty, &v.ty)?;
                }
                let len = vals.len();
                let ptr = self.new_reg();
                self.allocas.push_str(&format!(
                    "  {} = alloca [{} x {}]\n",
                    ptr,
                    len,
                    elem_ty.llvm()
                ));
                for (i, v) in vals.into_iter().enumerate() {
                    let v = self.coerce(v, &elem_ty)?;
                    let ep = self.new_reg();
                    self.emit(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        ep,
                        len,
                        elem_ty.llvm(),
                        ptr,
                        i
                    ));
                    self.emit(&format!(
                        "store {} {}, ptr {}",
                        elem_ty.llvm(),
                        v.repr,
                        ep
                    ));
                }
                Ok(LlValue::new(
                    LlTy::Array {
                        elem: Box::new(elem_ty),
                        len,
                    },
                    ptr,
                ))
            }
            IrExpr::Index { object, index } => {
                let obj = self.eval_expr(object)?;
                let (elem_ty, len) = match &obj.ty {
                    LlTy::Array { elem, len } => ((**elem).clone(), *len),
                    _ => {
                        return Err(format!(
                            "LLVM backend: indexing non-array type {}",
                            obj.ty.llvm()
                        ))
                    }
                };
                let idx = self.eval_expr(index)?;
                let idx = self.coerce(idx, &LlTy::Int { bits: 64, signed: false })?;
                let ptr = self.new_reg();
                self.emit(&format!(
                    "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                    ptr,
                    len,
                    elem_ty.llvm(),
                    obj.repr,
                    idx.repr
                ));
                let val = self.new_reg();
                self.emit(&format!(
                    "{} = load {}, ptr {}",
                    val,
                    elem_ty.llvm(),
                    ptr
                ));
                Ok(LlValue::new(elem_ty, val))
            }
            IrExpr::Match { expr, arms } => self.eval_match(expr, arms),
            IrExpr::Block(_)
            | IrExpr::Closure { .. }
            | IrExpr::MethodCall { .. } => Err(format!(
                "LLVM backend: expression {:?} is not yet supported",
                std::mem::discriminant(expr)
            )),
        }
    }

    fn eval_literal(&mut self, lit: &IrLiteral) -> Result<LlValue, String> {
        match lit {
            IrLiteral::Integer(v) => {
                let repr = if *v > i64::MAX as u64 {
                    (*v as i64).to_string()
                } else {
                    v.to_string()
                };
                Ok(LlValue::literal(
                    LlTy::Int { bits: 64, signed: true },
                    repr,
                ))
            }
            IrLiteral::Float(v) => {
                let repr = if v.is_finite() {
                    format!("{:.17e}", v)
                } else {
                    return Err("LLVM backend: non-finite float literal".to_string());
                };
                Ok(LlValue::literal(LlTy::Double, repr))
            }
            IrLiteral::Bool(v) => Ok(LlValue::literal(LlTy::I1, if *v { "true" } else { "false" })),
            IrLiteral::String(s) => {
                let global = self.m.add_string_global(s.as_bytes());
                Ok(LlValue::new(LlTy::Ptr, global))
            }
            IrLiteral::Char(_) => Err("LLVM backend: char literals are not yet supported".to_string()),
            IrLiteral::Unit => Ok(LlValue::new(LlTy::Void, "")),
        }
    }

    fn eval_binary(&mut self, op: IrBinOp, left: &IrExpr, right: &IrExpr) -> Result<LlValue, String> {
        if op == IrBinOp::Assign {
            let val = self.eval_expr(right)?;
            match left {
                IrExpr::Variable(name) => {
                    let slot = self
                        .lookup(name)
                        .ok_or_else(|| format!("LLVM backend: undefined variable `{}`", name))?;
                    let val = self.coerce(val, &slot.ty)?;
                    self.emit(&format!(
                        "store {} {}, ptr {}",
                        slot.ty.llvm(),
                        val.repr,
                        slot.ptr
                    ));
                    return Ok(val);
                }
                _ => {
                    return Err(
                        "LLVM backend: assignment to non-variable target is unsupported".to_string()
                    )
                }
            }
        }

        let l = self.eval_expr(left)?;
        let r = self.eval_expr(right)?;
        let (l, r) = self.unify(l, r)?;
        let rty = l.ty.clone();
        let rv = self.new_reg();

        let (inst, out_ty) = match op {
            IrBinOp::Add => (
                if rty == LlTy::Double {
                    "fadd double".to_string()
                } else if rty == LlTy::Float {
                    "fadd float".to_string()
                } else {
                    format!("add {}", rty.llvm())
                },
                rty.clone(),
            ),
            IrBinOp::Sub => (
                if rty == LlTy::Double {
                    "fsub double".to_string()
                } else if rty == LlTy::Float {
                    "fsub float".to_string()
                } else {
                    format!("sub {}", rty.llvm())
                },
                rty.clone(),
            ),
            IrBinOp::Mul => (
                if rty == LlTy::Double {
                    "fmul double".to_string()
                } else if rty == LlTy::Float {
                    "fmul float".to_string()
                } else {
                    format!("mul {}", rty.llvm())
                },
                rty.clone(),
            ),
            IrBinOp::Div => match &rty {
                LlTy::Double => ("fdiv double".to_string(), rty.clone()),
                LlTy::Float => ("fdiv float".to_string(), rty.clone()),
                LlTy::Int { signed, .. } => (
                    format!("{} {}", if *signed { "sdiv" } else { "udiv" }, rty.llvm()),
                    rty.clone(),
                ),
                _ => return Err("LLVM backend: unsupported division operand type".to_string()),
            },
            IrBinOp::Rem => match &rty {
                LlTy::Double => ("frem double".to_string(), rty.clone()),
                LlTy::Float => ("frem float".to_string(), rty.clone()),
                LlTy::Int { signed, .. } => (
                    format!("{} {}", if *signed { "srem" } else { "urem" }, rty.llvm()),
                    rty.clone(),
                ),
                _ => return Err("LLVM backend: unsupported remainder operand type".to_string()),
            },
            IrBinOp::Eq | IrBinOp::Ne | IrBinOp::Lt | IrBinOp::Le | IrBinOp::Gt | IrBinOp::Ge => {
                let pred = match &rty {
                    LlTy::Double | LlTy::Float => match op {
                        IrBinOp::Eq => "oeq",
                        IrBinOp::Ne => "one",
                        IrBinOp::Lt => "olt",
                        IrBinOp::Le => "ole",
                        IrBinOp::Gt => "ogt",
                        IrBinOp::Ge => "oge",
                        _ => unreachable!(),
                    },
                    LlTy::Int { signed, .. } => match op {
                        IrBinOp::Eq => "eq",
                        IrBinOp::Ne => "ne",
                        IrBinOp::Lt => if *signed { "slt" } else { "ult" },
                        IrBinOp::Le => if *signed { "sle" } else { "ule" },
                        IrBinOp::Gt => if *signed { "sgt" } else { "ugt" },
                        IrBinOp::Ge => if *signed { "sge" } else { "uge" },
                        _ => unreachable!(),
                    },
                    LlTy::I1 => match op {
                        IrBinOp::Eq => "eq",
                        IrBinOp::Ne => "ne",
                        _ => {
                            return Err(
                                "LLVM backend: ordering comparison on bool is unsupported"
                                    .to_string(),
                            )
                        }
                    },
                    _ => {
                        return Err(format!(
                            "LLVM backend: unsupported comparison on {}",
                            rty.llvm()
                        ))
                    }
                };
                if matches!(rty, LlTy::Double | LlTy::Float) {
                    self.emit(&format!(
                        "{} = fcmp {} {} {}, {}",
                        rv,
                        pred,
                        rty.llvm(),
                        l.repr,
                        r.repr
                    ));
                } else {
                    self.emit(&format!(
                        "{} = icmp {} {} {}, {}",
                        rv,
                        pred,
                        rty.llvm(),
                        l.repr,
                        r.repr
                    ));
                }
                return Ok(LlValue::new(LlTy::I1, rv));
            }
            IrBinOp::And => {
                if rty != LlTy::I1 {
                    return Err("LLVM backend: && requires bool operands".to_string());
                }
                self.emit(&format!("{} = and i1 {}, {}", rv, l.repr, r.repr));
                return Ok(LlValue::new(LlTy::I1, rv));
            }
            IrBinOp::Or => {
                if rty != LlTy::I1 {
                    return Err("LLVM backend: || requires bool operands".to_string());
                }
                self.emit(&format!("{} = or i1 {}, {}", rv, l.repr, r.repr));
                return Ok(LlValue::new(LlTy::I1, rv));
            }
            IrBinOp::Assign => unreachable!(),
        };

        if inst.starts_with("fadd double")
            || inst.starts_with("fsub double")
            || inst.starts_with("fmul double")
            || inst.starts_with("fdiv double")
            || inst.starts_with("frem double")
            || inst.starts_with("fadd float")
            || inst.starts_with("fsub float")
            || inst.starts_with("fmul float")
            || inst.starts_with("fdiv float")
            || inst.starts_with("frem float")
        {
            self.emit(&format!(
                "{} = {} {}, {}",
                rv, inst, l.repr, r.repr
            ));
        } else {
            self.emit(&format!(
                "{} = {} {}, {}",
                rv, inst, l.repr, r.repr
            ));
        }
        Ok(LlValue::new(out_ty, rv))
    }

    fn infer_expr_type(&self, expr: &IrExpr) -> Result<LlTy, String> {
        match expr {
            IrExpr::Literal(lit) => match lit {
                IrLiteral::Integer(_) => Ok(LlTy::Int { bits: 64, signed: true }),
                IrLiteral::Float(_) => Ok(LlTy::Double),
                IrLiteral::Bool(_) => Ok(LlTy::I1),
                IrLiteral::String(_) => Ok(LlTy::Ptr),
                IrLiteral::Unit => Ok(LlTy::Void),
                IrLiteral::Char(_) => {
                    Err("LLVM backend: char literals are not yet supported".to_string())
                }
            },
            IrExpr::Variable(name) => self
                .lookup(name)
                .map(|s| s.ty)
                .ok_or_else(|| format!("LLVM backend: undefined variable `{}`", name)),
            IrExpr::Unary { op, expr } => {
                let inner = self.infer_expr_type(expr)?;
                match op {
                    IrUnOp::Not if inner == LlTy::I1 => Ok(LlTy::I1),
                    IrUnOp::Neg if matches!(inner, LlTy::Int { .. } | LlTy::Double | LlTy::Float) => {
                        Ok(inner)
                    }
                    _ => Err(format!(
                        "LLVM backend: unsupported unary {:?} on {}",
                        op,
                        inner.llvm()
                    )),
                }
            }
            IrExpr::Binary { op, left, right } => {
                if *op == IrBinOp::Assign {
                    return self.infer_expr_type(right);
                }
                let l = self.infer_expr_type(left)?;
                let r = self.infer_expr_type(right)?;
                let merged = merge_ll_types(&l, &r)?;
                Ok(match op {
                    IrBinOp::Eq
                    | IrBinOp::Ne
                    | IrBinOp::Lt
                    | IrBinOp::Le
                    | IrBinOp::Gt
                    | IrBinOp::Ge
                    | IrBinOp::And
                    | IrBinOp::Or => LlTy::I1,
                    _ => merged,
                })
            }
            IrExpr::Call { function, .. } => {
                let name = match &**function {
                    IrExpr::Variable(n) => n.as_str(),
                    _ => return Err("LLVM backend: indirect calls are not yet supported".to_string()),
                };
                match name {
                    "emit_u64" | "emit_str" | "emit_line" | "emit_stderr" | "exit" => {
                        Ok(LlTy::Void)
                    }
                    "phase_get" | "phase_transition" | "phase_write" | "phase_read"
                    | "args_count" | "now_ns" => Ok(LlTy::Int { bits: 64, signed: false }),
                    "fold_scalar" => Ok(LlTy::Int { bits: 64, signed: false }),
                    "unfold_scalar" | "folded_observe" | "u64_to_f64" => Ok(LlTy::Double),
                    "args_get" => Ok(LlTy::Ptr),
                    _ => self
                        .m
                        .fn_sigs
                        .get(name)
                        .map(|s| s.ret.clone())
                        .ok_or_else(|| format!("LLVM backend: unknown function `{}`", name)),
                }
            }
            IrExpr::CurrentPhase | IrExpr::PhaseTransition { .. } => {
                Ok(LlTy::Int { bits: 64, signed: false })
            }
            IrExpr::Transition { value, .. } => self.infer_expr_type(value),
            IrExpr::MemoryRead { .. } | IrExpr::MemoryWrite { .. } => {
                Ok(LlTy::Int { bits: 64, signed: false })
            }
            IrExpr::Fold {
                value,
                target_phase,
                key,
            } => {
                if key.is_some() {
                    Ok(LlTy::Int { bits: 64, signed: false })
                } else if target_phase.is_some() {
                    let inner = self.infer_expr_type(value)?;
                    if inner == LlTy::Void {
                        return Err("LLVM backend: cannot fold a unit value".to_string());
                    }
                    Ok(LlTy::Struct {
                        name: None,
                        fields: vec![inner, LlTy::Int { bits: 64, signed: false }],
                    })
                } else {
                    Err("LLVM backend: fold requires a target phase".to_string())
                }
            }
            IrExpr::Unfold { folded, key } => {
                if key.is_some() {
                    Ok(LlTy::Double)
                } else {
                    let f = self.infer_expr_type(folded)?;
                    match f {
                        LlTy::Struct { fields, .. } if fields.len() == 2 => Ok(fields[0].clone()),
                        _ => Err(format!(
                            "LLVM backend: cannot unfold non-folded value of type {}",
                            f.llvm()
                        )),
                    }
                }
            }
            IrExpr::Superpose { branches } => {
                if branches.is_empty() {
                    return Ok(LlTy::Int { bits: 64, signed: true });
                }
                let mut ty = self.infer_expr_type(&branches[0].1)?;
                for (_, branch) in branches.iter().skip(1) {
                    let b = self.infer_expr_type(branch)?;
                    ty = merge_ll_types(&ty, &b)?;
                }
                Ok(ty)
            }
            IrExpr::If {
                then_expr,
                else_expr,
                ..
            } => {
                let a = self.infer_expr_type(then_expr)?;
                let b = self.infer_expr_type(else_expr)?;
                merge_ll_types(&a, &b)
            }
            IrExpr::Tuple(items) => {
                let mut fields = Vec::new();
                for item in items {
                    fields.push(self.infer_expr_type(item)?);
                }
                Ok(LlTy::Struct { name: None, fields })
            }
            IrExpr::TupleFieldAccess { object, index } => {
                let obj = self.infer_expr_type(object)?;
                match obj {
                    LlTy::Struct { fields, .. } => fields
                        .get(*index)
                        .cloned()
                        .ok_or_else(|| format!("tuple index {} out of bounds", index)),
                    other => Err(format!("tuple field access on {}", other.llvm())),
                }
            }
            IrExpr::Array(items) => {
                if items.is_empty() {
                    return Err("LLVM backend: empty array literals are not yet supported"
                        .to_string());
                }
                let mut elem_ty = self.infer_expr_type(&items[0])?;
                for item in items.iter().skip(1) {
                    let t = self.infer_expr_type(item)?;
                    elem_ty = merge_ll_types(&elem_ty, &t)?;
                }
                Ok(LlTy::Array {
                    elem: Box::new(elem_ty),
                    len: items.len(),
                })
            }
            IrExpr::Index { object, .. } => match self.infer_expr_type(object)? {
                LlTy::Array { elem, .. } => Ok(*elem),
                other => Err(format!("indexing non-array type {}", other.llvm())),
            },
            IrExpr::Match { arms, .. } => {
                if arms.is_empty() {
                    return Err("LLVM backend: match with no arms".to_string());
                }
                let mut ty = self.infer_expr_type(&arms[0].body)?;
                for arm in arms.iter().skip(1) {
                    let t = self.infer_expr_type(&arm.body)?;
                    ty = merge_ll_types(&ty, &t)?;
                }
                Ok(ty)
            }
            IrExpr::StructLiteral { name, .. } => self
                .m
                .structs
                .get(name)
                .cloned()
                .ok_or_else(|| format!("LLVM backend: unknown struct `{}`", name)),
            IrExpr::FieldAccess { object, field } => {
                let obj = self.infer_expr_type(object)?;
                match obj {
                    LlTy::Struct { name: Some(sname), fields } => {
                        let order = self
                            .m
                            .struct_fields
                            .get(&sname)
                            .ok_or_else(|| format!("unknown struct `{}`", sname))?;
                        let idx = order
                            .iter()
                            .position(|n| n == field)
                            .ok_or_else(|| format!("unknown field `{}` on `{}`", field, sname))?;
                        Ok(fields[idx].clone())
                    }
                    other => Err(format!("field access `.{}` on {}", field, other.llvm())),
                }
            }
            other => Err(format!(
                "LLVM backend: expression {:?} is not yet supported",
                std::mem::discriminant(other)
            )),
        }
    }

    fn eval_match(
        &mut self,
        subject_expr: &IrExpr,
        arms: &[IrMatchArm],
    ) -> Result<LlValue, String> {
        if arms.is_empty() {
            return Err("LLVM backend: match with no arms".to_string());
        }
        let subject = self.eval_expr(subject_expr)?;
        let mut result_ty = self.infer_expr_type(&arms[0].body)?;
        for arm in arms.iter().skip(1) {
            let t = self.infer_expr_type(&arm.body)?;
            result_ty = merge_ll_types(&result_ty, &t)?;
        }
        if result_ty == LlTy::Void {
            return Err("LLVM backend: match returning unit is unsupported".to_string());
        }
        let res_ptr = self.new_reg();
        self.allocas.push_str(&format!(
            "  {} = alloca {}\n",
            res_ptr,
            result_ty.llvm()
        ));
        let merge_l = self.new_label("match_merge");

        for arm in arms {
            let body_l = self.new_label("match_body");
            let next_l = self.new_label("match_next");
            let mut bindings: Vec<(String, VarSlot)> = Vec::new();
            let cond = self.pattern_condition(&arm.pattern, &subject, &mut bindings)?;
            match cond {
                Some(c) => {
                    self.emit(&format!(
                        "br i1 {}, label %{}, label %{}",
                        c, body_l, next_l
                    ));
                }
                None => {
                    self.emit(&format!("br label %{}", body_l));
                }
            }
            self.terminated = true;

            self.emit_label(&body_l);
            self.terminated = false;
            self.scopes.push(HashMap::new());
            for (name, slot) in &bindings {
                if let Some(scope) = self.scopes.last_mut() {
                    scope.insert(name.clone(), slot.clone());
                }
            }
            if let Some(guard) = &arm.guard {
                let g = self.eval_expr(guard)?;
                let g = self.coerce(g, &LlTy::I1)?;
                let ok_l = self.new_label("match_guard_ok");
                self.emit(&format!(
                    "br i1 {}, label %{}, label %{}",
                    g.repr, ok_l, next_l
                ));
                self.terminated = true;
                self.emit_label(&ok_l);
                self.terminated = false;
            }
            let value = self.eval_expr(&arm.body)?;
            let value = self.coerce(value, &result_ty)?;
            self.emit(&format!(
                "store {} {}, ptr {}",
                result_ty.llvm(),
                value.repr,
                res_ptr
            ));
            self.emit(&format!("br label %{}", merge_l));
            self.scopes.pop();

            self.emit_label(&next_l);
            self.terminated = false;
        }
        // No arm matched: trap.
        self.m.need_runtime = true;
        self.emit("call void @abort()");
        self.emit("unreachable");

        self.emit_label(&merge_l);
        self.terminated = false;
        let out = self.new_reg();
        self.emit(&format!(
            "{} = load {}, ptr {}",
            out,
            result_ty.llvm(),
            res_ptr
        ));
        Ok(LlValue::new(result_ty, out))
    }

    fn pattern_condition(
        &mut self,
        pattern: &IrPattern,
        subject: &LlValue,
        bindings: &mut Vec<(String, VarSlot)>,
    ) -> Result<Option<String>, String> {
        match pattern {
            IrPattern::Wildcard => Ok(None),
            IrPattern::Ident(name) => {
                let slot = self.alloc_slot(name, subject.ty.clone())?;
                self.emit(&format!(
                    "store {} {}, ptr {}",
                    subject.ty.llvm(),
                    subject.repr,
                    slot.ptr
                ));
                bindings.push((name.clone(), slot));
                Ok(None)
            }
            IrPattern::Literal(lit) => {
                let lit_val = self.eval_literal(lit)?;
                let (l, r) = self.unify(subject.clone(), lit_val)?;
                let cmp = self.new_reg();
                match &l.ty {
                    LlTy::Double | LlTy::Float => {
                        self.emit(&format!(
                            "{} = fcmp oeq {} {}, {}",
                            cmp,
                            l.ty.llvm(),
                            l.repr,
                            r.repr
                        ));
                    }
                    LlTy::Int { .. } | LlTy::I1 | LlTy::Ptr => {
                        if l.ty == LlTy::Ptr {
                            return Err(
                                "LLVM backend: string literal match patterns are unsupported"
                                    .to_string(),
                            );
                        }
                        self.emit(&format!(
                            "{} = icmp eq {} {}, {}",
                            cmp,
                            l.ty.llvm(),
                            l.repr,
                            r.repr
                        ));
                    }
                    other => {
                        return Err(format!(
                            "LLVM backend: unsupported match literal type {}",
                            other.llvm()
                        ))
                    }
                }
                Ok(Some(cmp))
            }
            IrPattern::Or(patterns) => {
                let mut combined: Option<String> = None;
                for p in patterns {
                    let cond = self.pattern_condition(p, subject, bindings)?;
                    combined = match (combined, cond) {
                        (None, c) => c,
                        (Some(a), Some(b)) => {
                            let r = self.new_reg();
                            self.emit(&format!("{} = or i1 {}, {}", r, a, b));
                            Some(r)
                        }
                        (Some(a), None) => Some(a),
                    };
                }
                Ok(combined)
            }
            other => Err(format!(
                "LLVM backend: match pattern {:?} is not yet supported",
                other
            )),
        }
    }

    fn eval_superpose(
        &mut self,
        branches: &[(Option<PhaseId>, IrExpr)],
    ) -> Result<LlValue, String> {
        if branches.is_empty() {
            return Ok(LlValue::new(
                LlTy::Int { bits: 64, signed: true },
                "0",
            ));
        }
        let labeled = branches.iter().any(|(p, _)| p.is_some());
        let mut prev_phase: Option<String> = None;
        if labeled {
            self.m.need_runtime = true;
            let prev = self.new_reg();
            self.emit(&format!("{} = call i64 @tetra_phase_get()", prev));
            prev_phase = Some(prev);
        }

        let mut values: Vec<LlValue> = Vec::new();
        for (phase, expr) in branches {
            if let Some(p) = phase {
                self.m.need_runtime = true;
                let tr = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_transition(i64 {})",
                    tr,
                    phase_id_u64(p)
                ));
            }
            values.push(self.eval_expr(expr)?);
        }
        if let Some(prev) = prev_phase {
            let restore = self.new_reg();
            self.emit(&format!(
                "{} = call i64 @tetra_phase_transition(i64 {})",
                restore, prev
            ));
        }

        // Collapse branch values with `+`, matching the Rust backend.
        let mut acc = values.remove(0);
        for v in values {
            let (a, b) = self.unify(acc, v)?;
            let r = self.new_reg();
            match &a.ty {
                LlTy::Double => {
                    self.emit(&format!("{} = fadd double {}, {}", r, a.repr, b.repr));
                }
                LlTy::Float => {
                    self.emit(&format!("{} = fadd float {}, {}", r, a.repr, b.repr));
                }
                LlTy::Int { .. } => {
                    self.emit(&format!(
                        "{} = add {} {}, {}",
                        r,
                        a.ty.llvm(),
                        a.repr,
                        b.repr
                    ));
                }
                other => {
                    return Err(format!(
                        "LLVM backend: cannot collapse superpose values of type {}",
                        other.llvm()
                    ))
                }
            }
            acc = LlValue::new(a.ty, r);
        }
        Ok(acc)
    }

    fn eval_call(&mut self, function: &IrExpr, args: &[IrExpr]) -> Result<LlValue, String> {
        let name = match function {
            IrExpr::Variable(name) => name.as_str(),
            _ => return Err("LLVM backend: indirect calls are not yet supported".to_string()),
        };

        // Builtins
        match name {
            "emit_u64" => {
                let v = self.eval_required_arg(name, args, 0)?;
                let v = self.coerce(v, &LlTy::Int { bits: 64, signed: false })?;
                let fmt = self.m.get_fmt("%llu\n");
                self.m.need_printf = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i32 (ptr, ...) @printf(ptr {}, i64 {})",
                    r, fmt, v.repr
                ));
                return Ok(LlValue::new(LlTy::Void, ""));
            }
            "emit_str" | "emit_line" => {
                let v = self.eval_required_arg(name, args, 0)?;
                if v.ty != LlTy::Ptr {
                    return Err(format!(
                        "LLVM backend: {} currently requires a String argument",
                        name
                    ));
                }
                let fmt = self
                    .m
                    .get_fmt(if name == "emit_line" { "%s\n" } else { "%s" });
                self.m.need_printf = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i32 (ptr, ...) @printf(ptr {}, ptr {})",
                    r, fmt, v.repr
                ));
                return Ok(LlValue::new(LlTy::Void, ""));
            }
            "emit_stderr" => {
                let v = self.eval_required_arg(name, args, 0)?;
                if v.ty != LlTy::Ptr {
                    return Err(
                        "LLVM backend: emit_stderr currently requires a String argument".to_string()
                    );
                }
                let fmt = self.m.get_fmt("%s");
                self.m.need_dprintf = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i32 (i32, ptr, ...) @dprintf(i32 2, ptr {}, ptr {})",
                    r, fmt, v.repr
                ));
                return Ok(LlValue::new(LlTy::Void, ""));
            }
            "exit" => {
                let v = self.eval_required_arg(name, args, 0)?;
                let v = self.coerce(v, &LlTy::Int { bits: 32, signed: true })?;
                self.m.need_exit = true;
                self.emit(&format!("call void @exit(i32 {})", v.repr));
                self.emit("unreachable");
                self.terminated = true;
                return Ok(LlValue::new(LlTy::Void, ""));
            }
            "phase_get" => {
                self.m.need_runtime = true;
                let r = self.new_reg();
                self.emit(&format!("{} = call i64 @tetra_phase_get()", r));
                return Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, r));
            }
            "phase_transition" => {
                let v = self.eval_required_arg(name, args, 0)?;
                let v = self.coerce(v, &LlTy::Int { bits: 64, signed: false })?;
                self.m.need_runtime = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_transition(i64 {})",
                    r, v.repr
                ));
                return Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, r));
            }
            "phase_write" => {
                let slot = self.eval_required_arg(name, args, 0)?;
                let slot = self.coerce(slot, &LlTy::Int { bits: 64, signed: false })?;
                let val = self.eval_required_arg(name, args, 1)?;
                let val = self.coerce(val, &LlTy::Int { bits: 64, signed: false })?;
                self.m.need_runtime = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_write(i64 {}, i64 {})",
                    r, slot.repr, val.repr
                ));
                return Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, r));
            }
            "phase_read" => {
                let slot = self.eval_required_arg(name, args, 0)?;
                let slot = self.coerce(slot, &LlTy::Int { bits: 64, signed: false })?;
                self.m.need_runtime = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_phase_read(i64 {})",
                    r, slot.repr
                ));
                return Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, r));
            }
            "fold_scalar" => {
                let v = self.eval_required_arg(name, args, 0)?;
                let v = self.coerce(v, &LlTy::Double)?;
                let k = self.eval_required_arg(name, args, 1)?;
                let k = self.coerce(k, &LlTy::Int { bits: 64, signed: false })?;
                self.m.need_runtime = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call i64 @tetra_fold_scalar(double {}, i64 {})",
                    r, v.repr, k.repr
                ));
                return Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, r));
            }
            "unfold_scalar" => {
                let f = self.eval_required_arg(name, args, 0)?;
                let f = self.coerce(f, &LlTy::Int { bits: 64, signed: false })?;
                let k = self.eval_required_arg(name, args, 1)?;
                let k = self.coerce(k, &LlTy::Int { bits: 64, signed: false })?;
                self.m.need_runtime = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call double @tetra_unfold_scalar(i64 {}, i64 {})",
                    r, f.repr, k.repr
                ));
                return Ok(LlValue::new(LlTy::Double, r));
            }
            "folded_observe" => {
                let f = self.eval_required_arg(name, args, 0)?;
                let f = self.coerce(f, &LlTy::Int { bits: 64, signed: false })?;
                self.m.need_runtime = true;
                let r = self.new_reg();
                self.emit(&format!(
                    "{} = call double @tetra_folded_observe(i64 {})",
                    r, f.repr
                ));
                return Ok(LlValue::new(LlTy::Double, r));
            }
            "u64_to_f64" => {
                let v = self.eval_required_arg(name, args, 0)?;
                let v = self.coerce(v, &LlTy::Int { bits: 64, signed: false })?;
                let r = self.new_reg();
                self.emit(&format!("{} = uitofp i64 {} to double", r, v.repr));
                return Ok(LlValue::new(LlTy::Double, r));
            }
            "now_ns" => {
                self.m.need_clock = true;
                let ts = self.new_reg();
                self.allocas
                    .push_str(&format!("  {} = alloca [2 x i64]\n", ts));
                let rc = self.new_reg();
                self.emit(&format!(
                    "{} = call i32 @clock_gettime(i32 1, ptr {})",
                    rc, ts
                ));
                let sec_ptr = self.new_reg();
                self.emit(&format!(
                    "{} = getelementptr [2 x i64], ptr {}, i64 0, i64 0",
                    sec_ptr, ts
                ));
                let sec = self.new_reg();
                self.emit(&format!("{} = load i64, ptr {}", sec, sec_ptr));
                let nsec_ptr = self.new_reg();
                self.emit(&format!(
                    "{} = getelementptr [2 x i64], ptr {}, i64 0, i64 1",
                    nsec_ptr, ts
                ));
                let nsec = self.new_reg();
                self.emit(&format!("{} = load i64, ptr {}", nsec, nsec_ptr));
                let scaled = self.new_reg();
                self.emit(&format!("{} = mul i64 {}, 1000000000", scaled, sec));
                let total = self.new_reg();
                self.emit(&format!("{} = add i64 {}, {}", total, scaled, nsec));
                return Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, total));
            }
            "args_count" => {
                self.m.need_args = true;
                let raw = self.new_reg();
                self.emit(&format!("{} = load i32, ptr @tetra_argc", raw));
                let ext = self.new_reg();
                self.emit(&format!("{} = zext i32 {} to i64", ext, raw));
                let sub = self.new_reg();
                self.emit(&format!("{} = sub i64 {}, 1", sub, ext));
                let neg = self.new_reg();
                self.emit(&format!("{} = icmp slt i64 {}, 0", neg, sub));
                let cnt = self.new_reg();
                self.emit(&format!(
                    "{} = select i1 {}, i64 0, i64 {}",
                    cnt, neg, sub
                ));
                return Ok(LlValue::new(LlTy::Int { bits: 64, signed: false }, cnt));
            }
            "args_get" => {
                self.m.need_args = true;
                let idx = self.eval_required_arg(name, args, 0)?;
                let idx = self.coerce(idx, &LlTy::Int { bits: 64, signed: false })?;
                let gi = self.new_reg();
                self.emit(&format!("{} = add i64 {}, 1", gi, idx.repr));
                let argv = self.new_reg();
                self.emit(&format!("{} = load ptr, ptr @tetra_argv", argv));
                let slot = self.new_reg();
                self.emit(&format!(
                    "{} = getelementptr ptr, ptr {}, i64 {}",
                    slot, argv, gi
                ));
                let out = self.new_reg();
                self.emit(&format!("{} = load ptr, ptr {}", out, slot));
                return Ok(LlValue::new(LlTy::Ptr, out));
            }
            _ => {}
        }

        // User-defined function
        let sig = self
            .m
            .fn_sigs
            .get(name)
            .cloned()
            .ok_or_else(|| format!("LLVM backend: unknown function `{}`", name))?;
        if args.len() != sig.params.len() {
            return Err(format!(
                "LLVM backend: function `{}` expects {} args, got {}",
                name,
                sig.params.len(),
                args.len()
            ));
        }
        let mut arg_strs = Vec::new();
        for (arg, param_ty) in args.iter().zip(sig.params.iter()) {
            let v = self.eval_expr(arg)?;
            let v = self.coerce(v, param_ty)?;
            arg_strs.push(format!("{} {}", param_ty.llvm(), v.repr));
        }
        let r = self.new_reg();
        if sig.ret == LlTy::Void {
            self.emit(&format!(
                "call void @{}({})",
                sig.symbol,
                arg_strs.join(", ")
            ));
            Ok(LlValue::new(LlTy::Void, ""))
        } else {
            self.emit(&format!(
                "{} = call {} @{}({})",
                r,
                sig.ret.llvm(),
                sig.symbol,
                arg_strs.join(", ")
            ));
            Ok(LlValue::new(sig.ret, r))
        }
    }

    fn eval_required_arg(
        &mut self,
        name: &str,
        args: &[IrExpr],
        index: usize,
    ) -> Result<LlValue, String> {
        match args.get(index) {
            Some(arg) => self.eval_expr(arg),
            None => Err(format!(
                "LLVM backend: `{}` is missing argument {}",
                name,
                index + 1
            )),
        }
    }
}

fn merge_ll_types(a: &LlTy, b: &LlTy) -> Result<LlTy, String> {
    if a == b {
        return Ok(a.clone());
    }
    match (a, b) {
        (
            LlTy::Int {
                bits: ab,
                signed: asg,
            },
            LlTy::Int {
                bits: bb,
                signed: bsg,
            },
        ) => {
            let bits = (*ab).max(*bb);
            let signed = if ab == bb {
                *asg && *bsg
            } else if *ab > *bb {
                *asg
            } else {
                *bsg
            };
            Ok(LlTy::Int { bits, signed })
        }
        (LlTy::Double, _) | (_, LlTy::Double) => Ok(LlTy::Double),
        (LlTy::Float, _) | (_, LlTy::Float) => Ok(LlTy::Float),
        (LlTy::Ptr, LlTy::Ptr) => Ok(LlTy::Ptr),
        _ => Err(format!(
            "LLVM backend: incompatible types {} and {}",
            a.llvm(),
            b.llvm()
        )),
    }
}

fn phase_id_u64(phase: &PhaseId) -> u64 {
    match phase {
        PhaseId::Single(n) => *n as u64,
        PhaseId::Range(start, _) => *start as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::ir::lower_program;
    use crate::compiler::parser::Parser;

    fn llvm_for(source: &str) -> String {
        let mut parser = Parser::new(source);
        let program = parser.parse_program().expect("parse failed");
        let ir = lower_program(&program);
        emit_llvm(&ir).expect("llvm emission failed")
    }

    #[test]
    fn emits_basic_function_and_main_wrapper() {
        let ll = llvm_for("fn main_fn() -> u64 { let x: u64 = 40; return x + 2; }");
        assert!(ll.contains("define i64 @tetra_fn_main_fn()"));
        assert!(ll.contains("define i32 @main(i32 %argc, ptr %argv)"));
        assert!(ll.contains("add i64"));
    }

    #[test]
    fn emits_control_flow_and_phase_helpers() {
        let ll = llvm_for(
            r#"
            fn main_fn() {
                phase_transition(3);
                phase_write(0, 42);
                let mut i = 0;
                while (i < 3) { i = i + 1; }
                let x = phase_read(0);
                let f = fold_scalar(u64_to_f64(x), 7);
                let r = unfold_scalar(f, 7);
                let s = superpose { Phase(0): 1, Phase(1): 2 };
                emit_u64(x + s);
            }
            "#,
        );
        assert!(ll.contains("@tetra_phase_transition"));
        assert!(ll.contains("@tetra_phase_write"));
        assert!(ll.contains("@tetra_fold_scalar"));
        assert!(ll.contains("@tetra_unfold_scalar"));
        assert!(ll.contains("while_cond"));
        assert!(ll.contains("@printf"));
    }

    #[test]
    fn emits_generic_fold_if_expression_and_args() {
        let ll = llvm_for(
            r#"
            fn main_fn() {
                let x: u64 = 5;
                let y = if (x > 3) 40 else 0;
                let f = fold(y, Phase(2));
                let v = unfold(f);
                emit_u64(v + args_count());
                emit_line(args_get(0));
            }
            "#,
        );
        assert!(ll.contains("insertvalue { i64, i64 }"));
        assert!(ll.contains("extractvalue { i64, i64 }"));
        assert!(ll.contains("ifexpr_then"));
        assert!(ll.contains("@tetra_argc"));
        assert!(ll.contains("@tetra_argv"));
    }

    #[test]
    fn unsupported_constructs_return_clear_error() {
        let mut parser = Parser::new("fn main_fn() { let x = foo.bar(); }");
        let program = parser.parse_program().expect("parse failed");
        let ir = lower_program(&program);
        let err = emit_llvm(&ir).unwrap_err();
        assert!(err.contains("not yet supported"), "unexpected error: {}", err);
    }
}
