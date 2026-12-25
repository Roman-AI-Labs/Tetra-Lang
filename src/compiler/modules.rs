//! Cross-file module/import loader.
//!
//! Supports local file modules resolved relative to the importing source file:
//! - `import foo;` / `import foo::bar;`
//! - `use foo;` / `use foo::{a, b};`
//!
//! Imported files are parsed, recursively expanded, and flattened into the
//! program. Qualified references such as `foo::bar` are rewritten to the
//! unqualified imported item name so all backends (Rust, LLVM, interpreter) see
//! a single flattened program. External `std::...` imports are left untouched.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::compiler::lexer::Lexer;
use crate::compiler::parser::ast::*;
use crate::compiler::parser::Parser;

#[derive(Debug, Clone)]
pub struct ModuleError {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl ModuleError {
    fn new(file: &Path, line: usize, column: usize, message: impl Into<String>) -> Self {
        Self {
            file: file.display().to_string(),
            line,
            column,
            message: message.into(),
        }
    }
}

/// Expand local imports for a parsed main program.
pub fn expand_imports(main_path: &Path, program: Program) -> Result<Program, ModuleError> {
    let mut stack = Vec::new();
    let mut visited = HashMap::new();
    let mut mappings: HashMap<Vec<String>, HashSet<String>> = HashMap::new();
    let mut merged = Vec::new();

    let main_dir = main_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    expand_items(
        main_path,
        &main_dir,
        program.items,
        &mut stack,
        &mut visited,
        &mut mappings,
        &mut merged,
    )?;

    let mut out = Program { items: merged };
    rewrite_program_paths(&mut out, &mappings);
    Ok(out)
}

fn expand_items(
    file: &Path,
    base_dir: &Path,
    items: Vec<Node<Item>>,
    stack: &mut Vec<PathBuf>,
    visited: &mut HashMap<PathBuf, HashSet<String>>,
    mappings: &mut HashMap<Vec<String>, HashSet<String>>,
    out: &mut Vec<Node<Item>>,
) -> Result<(), ModuleError> {
    for item in items {
        match &item.node {
            Item::Import(import) => {
                // External std imports are not resolved by the local loader.
                if import.path.first().map(|i| i.name == "std").unwrap_or(false) {
                    continue;
                }
                let module_key: Vec<String> = import
                    .path
                    .iter()
                    .map(|i| i.name.clone())
                    .collect();
                if let Some(module_file) = resolve_module_file(base_dir, &module_key, file)? {
                    let exports = load_module(
                        &module_file,
                        module_key.clone(),
                        stack,
                        visited,
                        mappings,
                        out,
                    )?;
                    mappings.entry(module_key).or_default().extend(exports);
                } else if module_key.len() == 1 {
                    return Err(ModuleError::new(
                        file,
                        1,
                        1,
                        format!("cannot resolve module `{}`", module_key.join("::")),
                    ));
                }
            }
            Item::Use(use_decl) => {
                if use_decl
                    .path
                    .first()
                    .map(|i| i.name == "std")
                    .unwrap_or(false)
                {
                    continue;
                }
                let module_key: Vec<String> = use_decl
                    .path
                    .iter()
                    .map(|i| i.name.clone())
                    .collect();
                if let Some(module_file) = resolve_module_file(base_dir, &module_key, file)? {
                    let exports = load_module(
                        &module_file,
                        module_key.clone(),
                        stack,
                        visited,
                        mappings,
                        out,
                    )?;
                    mappings.entry(module_key).or_default().extend(exports);
                } else if module_key.len() == 1 {
                    return Err(ModuleError::new(
                        file,
                        1,
                        1,
                        format!("cannot resolve module `{}`", module_key.join("::")),
                    ));
                }
            }
            Item::Module(module_decl) if module_decl.items.is_empty() => {
                // File-level `module name;` declaration: keep no wrapper item.
            }
            _ => out.push(item),
        }
    }
    Ok(())
}

fn load_module(
    module_file: &Path,
    module_key: Vec<String>,
    stack: &mut Vec<PathBuf>,
    visited: &mut HashMap<PathBuf, HashSet<String>>,
    mappings: &mut HashMap<Vec<String>, HashSet<String>>,
    out: &mut Vec<Node<Item>>,
) -> Result<HashSet<String>, ModuleError> {
    let canonical = fs::canonicalize(module_file).unwrap_or_else(|_| module_file.to_path_buf());
    if let Some(exports) = visited.get(&canonical) {
        return Ok(exports.clone());
    }
    if stack.contains(&canonical) {
        return Err(ModuleError::new(
            module_file,
            1,
            1,
            format!("cyclic module import involving `{}`", module_file.display()),
        ));
    }
    stack.push(canonical.clone());
    let source = fs::read_to_string(&canonical)
        .map_err(|e| ModuleError::new(module_file, 1, 1, format!("could not read module: {}", e)))?;
    let mut lexer = Lexer::new(&source);
    if let Err(e) = lexer.tokenize() {
        return Err(ModuleError::new(module_file, 1, 1, format!("lex error: {}", e)));
    }
    let mut parser = Parser::new(&source);
    let program = parser.parse_program().map_err(|errors| {
        let first = errors.first();
        let (line, column) = first
            .map(|e| (e.span().line, e.span().column))
            .unwrap_or((1, 1));
        let message = errors
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ");
        ModuleError::new(module_file, line, column, message)
    })?;
    let module_dir = canonical
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));

    let before = out.len();
    let mut exports = HashSet::new();
    // Collect top-level names before expansion so qualified paths can be mapped.
    for item in &program.items {
        if let Some(name) = item_export_name(&item.node) {
            exports.insert(name);
        }
    }
    expand_items(
        &canonical,
        &module_dir,
        program.items,
        stack,
        visited,
        mappings,
        out,
    )?;
    // Remove any module items added by nested expansions from export set? Keep
    // only this module's direct exports.
    let direct_exports: HashSet<String> = out[before..]
        .iter()
        .filter_map(|i| item_export_name(&i.node))
        .collect();
    let _ = direct_exports;
    stack.pop();
    visited.insert(canonical, exports.clone());
    mappings.insert(module_key, exports.clone());
    Ok(exports)
}

fn item_export_name(item: &Item) -> Option<String> {
    match item {
        Item::Fn(f) => Some(f.name.name.clone()),
        Item::Struct(s) => Some(s.name.name.clone()),
        Item::Enum(e) => Some(e.name.name.clone()),
        Item::Const(c) => Some(c.name.name.clone()),
        _ => None,
    }
}

fn parse_manifest_path_deps(manifest: &Path) -> Vec<(String, PathBuf)> {
    let Ok(text) = fs::read_to_string(manifest) else {
        return Vec::new();
    };
    let base = manifest.parent().unwrap_or_else(|| Path::new("."));
    let mut section = String::new();
    let mut out = Vec::new();
    let mut table_name: Option<String> = None;
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            table_name = section
                .strip_prefix("dependencies.")
                .map(|s| s.trim().to_string());
            continue;
        }
        if section == "dependencies" {
            if let Some((key, value)) = line.split_once('=') {
                let key = key.trim().to_string();
                let value = value.trim();
                if let Some(rest) = value.strip_prefix('{') {
                    for part in rest.trim_end_matches('}').split(',') {
                        if let Some((k, v)) = part.split_once('=') {
                            if k.trim() == "path" {
                                let p = v.trim().trim_matches('"').trim_matches('\'');
                                out.push((key.clone(), base.join(p)));
                            }
                        }
                    }
                }
            }
        } else if let Some(name) = &table_name {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == "path" {
                    let p = v.trim().trim_matches('"').trim_matches('\'');
                    out.push((name.clone(), base.join(p)));
                }
            }
        }
    }
    out
}

fn resolve_module_file(
    base_dir: &Path,
    module_key: &[String],
    _importer: &Path,
) -> Result<Option<PathBuf>, ModuleError> {
    if module_key.is_empty() {
        return Ok(None);
    }
    let joined = module_key.join("/");
    let candidates = [
        base_dir.join(format!("{}.tetra", joined)),
        base_dir.join(&joined).join("mod.tetra"),
        base_dir.join("src").join(format!("{}.tetra", joined)),
        base_dir.join("src").join(&joined).join("mod.tetra"),
    ];
    for c in &candidates {
        if c.is_file() {
            return Ok(Some(c.clone()));
        }
    }
    // Search ancestor project manifests for local path dependencies.
    let mut dir = Some(base_dir.to_path_buf());
    for _ in 0..5 {
        let Some(d) = dir else { break };
        let manifest = d.join("Tetra.toml");
        if manifest.is_file() {
            for (dep_name, dep_dir) in parse_manifest_path_deps(&manifest) {
                if dep_name == module_key[0] {
                    let rest = module_key[1..].join("/");
                    let dep_candidates = if rest.is_empty() {
                        vec![
                            dep_dir.join("src/main.tetra"),
                            dep_dir.join(format!("{}.tetra", dep_name)),
                            dep_dir.join("src").join(format!("{}.tetra", dep_name)),
                        ]
                    } else {
                        vec![
                            dep_dir.join("src").join(format!("{}.tetra", rest)),
                            dep_dir.join(format!("{}.tetra", rest)),
                            dep_dir.join("src").join(&rest).join("mod.tetra"),
                            dep_dir.join(&rest).join("mod.tetra"),
                        ]
                    };
                    for c in dep_candidates {
                        if c.is_file() {
                            return Ok(Some(c));
                        }
                    }
                }
            }
        }
        dir = d.parent().map(|p| p.to_path_buf());
    }
    Ok(None)
}

fn rewrite_program_paths(
    program: &mut Program,
    mappings: &HashMap<Vec<String>, HashSet<String>>,
) {
    for item in &mut program.items {
        rewrite_item(&mut item.node, mappings);
    }
}

fn rewrite_item(item: &mut Item, mappings: &HashMap<Vec<String>, HashSet<String>>) {
    match item {
        Item::Fn(f) => rewrite_block(&mut f.body.node, mappings),
        Item::Transition(t) => rewrite_block(&mut t.body.node, mappings),
        Item::Const(c) => rewrite_expr(&mut c.value.node, mappings),
        Item::Impl(i) => {
            for entry in &mut i.items {
                match &mut entry.node {
                    ImplItem::Fn(f) => rewrite_block(&mut f.body.node, mappings),
                    ImplItem::Const(c) => rewrite_expr(&mut c.value.node, mappings),
                }
            }
        }
        Item::Module(m) => {
            for sub in &mut m.items {
                rewrite_item(&mut sub.node, mappings);
            }
        }
        _ => {}
    }
}

fn rewrite_block(block: &mut Block, mappings: &HashMap<Vec<String>, HashSet<String>>) {
    for stmt in &mut block.stmts {
        rewrite_stmt(&mut stmt.node, mappings);
    }
}

fn rewrite_stmt(stmt: &mut Stmt, mappings: &HashMap<Vec<String>, HashSet<String>>) {
    match stmt {
        Stmt::Expr(e) => rewrite_expr(&mut e.node, mappings),
        Stmt::Let(l) => rewrite_expr(&mut l.value.node, mappings),
        Stmt::Return(Some(e)) => rewrite_expr(&mut e.node, mappings),
        Stmt::Return(None) | Stmt::Break | Stmt::Continue => {}
        Stmt::If(if_stmt) => {
            rewrite_expr(&mut if_stmt.condition.node, mappings);
            rewrite_block(&mut if_stmt.then_block, mappings);
            for (c, b) in &mut if_stmt.elifs {
                rewrite_expr(&mut c.node, mappings);
                rewrite_block(b, mappings);
            }
            if let Some(b) = &mut if_stmt.else_block {
                rewrite_block(b, mappings);
            }
        }
        Stmt::Loop(b) => rewrite_block(&mut b.node, mappings),
        Stmt::While(c, b) => {
            rewrite_expr(&mut c.node, mappings);
            rewrite_block(&mut b.node, mappings);
        }
        Stmt::For(_, iter, b) => {
            rewrite_expr(&mut iter.node, mappings);
            rewrite_block(&mut b.node, mappings);
        }
        Stmt::FoldPhase(f) => rewrite_expr(&mut f.source.node, mappings),
        Stmt::UnfoldPhase(u) => rewrite_expr(&mut u.folded_expr.node, mappings),
        Stmt::JumpPhase(j) => {
            if let Some(c) = &mut j.condition {
                rewrite_expr(&mut c.node, mappings);
            }
        }
        Stmt::ContinuePhase(_) => {}
        Stmt::AssertPhase(a) => rewrite_expr(&mut a.condition.node, mappings),
    }
}

fn rewrite_expr(expr: &mut Expr, mappings: &HashMap<Vec<String>, HashSet<String>>) {
    match expr {
        Expr::Path(path) => {
            if let Some(rewritten) = resolve_qualified_path(path, mappings) {
                *expr = Expr::Ident(Ident::new(rewritten, path[0].span.clone()));
            }
        }
        Expr::FieldAccess(o, _) | Expr::TupleFieldAccess(o, _) => rewrite_expr(&mut o.node, mappings),
        Expr::Index(o, i) => {
            rewrite_expr(&mut o.node, mappings);
            rewrite_expr(&mut i.node, mappings);
        }
        Expr::Unary(_, o) => rewrite_expr(&mut o.node, mappings),
        Expr::Binary(_, l, r) => {
            rewrite_expr(&mut l.node, mappings);
            rewrite_expr(&mut r.node, mappings);
        }
        Expr::IfExpr(i) => {
            rewrite_expr(&mut i.condition.node, mappings);
            rewrite_expr(&mut i.then_expr.node, mappings);
            rewrite_expr(&mut i.else_expr.node, mappings);
        }
        Expr::Match(m) => {
            rewrite_expr(&mut m.expr.node, mappings);
            for arm in &mut m.arms {
                if let Some(g) = &mut arm.guard {
                    rewrite_expr(&mut g.node, mappings);
                }
                rewrite_expr(&mut arm.body.node, mappings);
            }
        }
        Expr::Tuple(items) | Expr::Array(items) => {
            for item in items {
                rewrite_expr(&mut item.node, mappings);
            }
        }
        Expr::Block(b) => rewrite_block(&mut b.node, mappings),
        Expr::Closure(c) => rewrite_expr(&mut c.body.node, mappings),
        Expr::StructLiteral(s) => {
            for (_, e) in &mut s.fields {
                rewrite_expr(&mut e.node, mappings);
            }
        }
        Expr::EnumStructLiteral(s) => {
            for (_, e) in &mut s.fields {
                rewrite_expr(&mut e.node, mappings);
            }
        }
        Expr::Call(c) => {
            rewrite_expr(&mut c.function.node, mappings);
            for a in &mut c.args {
                rewrite_expr(&mut a.node, mappings);
            }
        }
        Expr::MethodCall(o, _, args) => {
            rewrite_expr(&mut o.node, mappings);
            for a in args {
                rewrite_expr(&mut a.node, mappings);
            }
        }
        Expr::Superpose(s) => {
            for e in &mut s.expressions {
                rewrite_expr(&mut e.node, mappings);
            }
        }
        Expr::SuperposeLabeled(s) => {
            for (_, e) in &mut s.branches {
                rewrite_expr(&mut e.node, mappings);
            }
        }
        Expr::Fold(f) => rewrite_expr(&mut f.data.node, mappings),
        Expr::Unfold(u) => rewrite_expr(&mut u.folded_data.node, mappings),
        Expr::TransitionExpr(t) => rewrite_expr(&mut t.expr.node, mappings),
        Expr::Literal(_) | Expr::Ident(_) | Expr::CurrentPhase => {}
    }
}

fn resolve_qualified_path(
    path: &[Ident],
    mappings: &HashMap<Vec<String>, HashSet<String>>,
) -> Option<String> {
    if path.len() < 2 {
        return None;
    }
    for (module_key, exports) in mappings {
        if path.len() == module_key.len() + 1
            && path[..module_key.len()]
                .iter()
                .map(|i| i.name.as_str())
                .eq(module_key.iter().map(|s| s.as_str()))
        {
            let item = &path[module_key.len()].name;
            if exports.contains(item) {
                return Some(item.clone());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("tetra-modules-{}-{}-{}", tag, std::process::id(), nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn expands_local_import_and_rewrites_qualified_paths() {
        let dir = temp_dir("import");
        let helper = dir.join("helper.tetra");
        fs::write(&helper, "fn double(x: u64) -> u64 { return x * 2; }\n").unwrap();
        let main = dir.join("main.tetra");
        let source = "import helper;\nfn main_fn() { emit_u64(helper::double(21)); }\n";
        fs::write(&main, source).unwrap();
        let mut parser = Parser::new(source);
        let program = parser.parse_program().unwrap();
        let expanded = expand_imports(&main, program).unwrap();
        assert!(expanded.items.iter().any(|i| matches!(&i.node, Item::Fn(f) if f.name.name == "double")));
        // Qualified path should be rewritten to an unqualified identifier.
        let main_fn = expanded
            .items
            .iter()
            .find_map(|i| match &i.node {
                Item::Fn(f) if f.name.name == "main_fn" => Some(f),
                _ => None,
            })
            .unwrap();
        let body = &main_fn.body.node.stmts[0];
        match &body.node {
            Stmt::Expr(e) => match &e.node {
                Expr::Call(outer) => match &outer.args[0].node {
                    Expr::Call(inner) => {
                        assert!(matches!(&inner.function.node, Expr::Ident(id) if id.name == "double"))
                    }
                    other => panic!("unexpected inner expr: {:?}", other),
                },
                other => panic!("unexpected expr: {:?}", other),
            },
            other => panic!("unexpected stmt: {:?}", other),
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reports_missing_module() {
        let dir = temp_dir("missing");
        let main = dir.join("main.tetra");
        let source = "import nope;\nfn main_fn() {}\n";
        let mut parser = Parser::new(source);
        let program = parser.parse_program().unwrap();
        let err = expand_imports(&main, program).unwrap_err();
        assert!(err.message.contains("cannot resolve module"));
        let _ = fs::remove_dir_all(&dir);
    }
}
