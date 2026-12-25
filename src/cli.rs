//! Native `Tetra` command-line interface.
//!
//! User-facing commands:
//!   Tetra <file.tetra> [args...]     compile and run (default shorthand)
//!   Tetra run <file.tetra> [args...]
//!   Tetra build <file.tetra> [-o PATH]
//!   Tetra check <file.tetra>
//!   Tetra test [path...]
//!   Tetra fmt <file.tetra...> [--check]
//!   Tetra bench [benchmark.sh args...]
//!   Tetra ir <file.tetra>
//!   Tetra --version | --help

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::compiler::codegen::CodeGenerator;
use crate::compiler::diagnostics::Diagnostic;
use crate::compiler::lexer::error::LexError;
use crate::compiler::lexer::Lexer;
use crate::compiler::parser::Parser;
use crate::compiler::semantic::analyze_program;
use crate::compiler::typechecker::TypeChecker;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

const HELP: &str = "\
Tetra programming language CLI

USAGE:
    Tetra <file.tetra> [args...]       Compile and run (shorthand)
    Tetra run [--backend rust|llvm|interp] <file.tetra> [args...]
                                       Compile and execute a program
    Tetra build [--backend rust|llvm] <file.tetra> [-o PATH]
                                       Compile to a native executable
    Tetra check <file.tetra>           Parse, validate and type-check
    Tetra lint [--deny-warnings] [file.tetra]
                                       Run static lint rules
    Tetra new <name>                   Create a new Tetra project
    Tetra init [name]                  Initialize a project in the current directory
    Tetra add <pkg> --path DIR         Add a local path dependency
    Tetra remove <pkg>                 Remove a dependency
    Tetra update                       Resolve dependencies and write Tetra.lock
    Tetra test [path...]               Run Tetra test programs
    Tetra fmt <file.tetra...> [--check] Format Tetra source files
    Tetra bench [args...]              Run the benchmark suite
    Tetra ir <file.tetra>              Print the lowered Tetra IR
    Tetra llvm <file.tetra>            Print experimental LLVM IR
    Tetra lsp                          Run the Language Server Protocol server
    Tetra --version                    Print version
    Tetra --help                       Show this help

EXIT CODES:
    The program's own exit code is preserved by `Tetra` and `Tetra run`.
    2 is used for CLI/usage errors, 1 for compilation failures.
";

/// Entry point used by the `Tetra` and `tetra` binaries.
pub fn run_from_env() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let code = run(args);
    // ExitCode::from accepts u8; clamp larger Unix exit codes via raw exit
    // where needed. Program exit codes are normally 0..=255 already.
    ExitCode::from(code as u8)
}

/// Testable CLI driver returning a process exit code.
pub fn run(args: Vec<OsString>) -> i32 {
    if args.is_empty() {
        eprint!("{}", HELP);
        return 2;
    }

    let first = match args[0].to_str() {
        Some(s) => s,
        None => {
            eprintln!("error: invalid UTF-8 in command line");
            return 2;
        }
    };

    match first {
        "--help" | "-h" | "help" => {
            print!("{}", HELP);
            0
        }
        "--version" | "-V" | "version" => {
            println!("Tetra {}", VERSION);
            0
        }
        "run" => cmd_run(&args[1..]),
        "build" => cmd_build(&args[1..]),
        "check" => cmd_check(&args[1..]),
        "lint" => cmd_lint(&args[1..]),
        "new" => cmd_new(&args[1..]),
        "init" => cmd_init(&args[1..]),
        "add" => cmd_add(&args[1..]),
        "remove" | "rm" => cmd_remove(&args[1..]),
        "update" => cmd_update(&args[1..]),
        "test" => cmd_test(&args[1..]),
        "fmt" | "format" => cmd_fmt(&args[1..]),
        "bench" | "benchmark" => cmd_bench(&args[1..]),
        "ir" => cmd_ir(&args[1..]),
        "llvm" => cmd_llvm(&args[1..]),
        "lsp" => crate::lsp::run_lsp(),
        other if other == "--backend" || other.starts_with("--backend=") => cmd_run(&args),
        other if other.starts_with('-') => {
            eprintln!("error: unknown option '{}'", other);
            eprintln!("Run `Tetra --help` for usage.");
            2
        }
        _ => {
            // Default shorthand: `Tetra file.tetra [program args...]`
            cmd_run(&args)
        }
    }
}

// ============================================================================
// Command implementations
// ============================================================================

#[derive(Debug, Clone, PartialEq)]
struct Dependency {
    name: String,
    version: Option<String>,
    path: Option<String>,
}

#[derive(Debug, Clone)]
struct ProjectManifest {
    name: String,
    version: String,
    entry: PathBuf,
    dependencies: Vec<Dependency>,
}

fn unquote_toml(value: &str) -> String {
    value.trim().trim_matches('"').trim_matches('\'').to_string()
}

fn parse_inline_dependency(name: &str, value: &str) -> Dependency {
    let trimmed = value.trim();
    if trimmed.starts_with('{') && trimmed.ends_with('}') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let mut path = None;
        let mut version = None;
        for part in inner.split(',') {
            if let Some((k, v)) = part.split_once('=') {
                let k = k.trim();
                let v = unquote_toml(v);
                match k {
                    "path" => path = Some(v),
                    "version" => version = Some(v),
                    _ => {}
                }
            }
        }
        Dependency {
            name: name.to_string(),
            version,
            path,
        }
    } else {
        Dependency {
            name: name.to_string(),
            version: Some(unquote_toml(trimmed)),
            path: None,
        }
    }
}

fn parse_manifest_str(text: &str) -> Result<ProjectManifest, String> {
    let mut section = String::new();
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut entry: Option<String> = None;
    let mut dependencies: Vec<Dependency> = Vec::new();
    let mut table_dep: Option<Dependency> = None;

    let flush_table_dep = |deps: &mut Vec<Dependency>, dep: &mut Option<Dependency>| {
        if let Some(d) = dep.take() {
            if let Some(existing) = deps.iter_mut().find(|e| e.name == d.name) {
                *existing = d;
            } else {
                deps.push(d);
            }
        }
    };

    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            flush_table_dep(&mut dependencies, &mut table_dep);
            section = line[1..line.len() - 1].trim().to_string();
            if let Some(dep_name) = section.strip_prefix("dependencies.") {
                table_dep = Some(Dependency {
                    name: dep_name.trim().to_string(),
                    version: None,
                    path: None,
                });
            }
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            let value = value.trim();
            if section == "package" || section.is_empty() {
                let value = unquote_toml(value);
                match key {
                    "name" => name = Some(value),
                    "version" => version = Some(value),
                    "entry" => entry = Some(value),
                    _ => {}
                }
            } else if section == "dependencies" {
                let dep = parse_inline_dependency(key, value);
                if let Some(existing) = dependencies.iter_mut().find(|e| e.name == dep.name) {
                    *existing = dep;
                } else {
                    dependencies.push(dep);
                }
            } else if let Some(dep) = table_dep.as_mut() {
                match key {
                    "path" => dep.path = Some(unquote_toml(value)),
                    "version" => dep.version = Some(unquote_toml(value)),
                    _ => {}
                }
            }
        }
    }
    flush_table_dep(&mut dependencies, &mut table_dep);

    let name = name
        .filter(|n| !n.trim().is_empty())
        .ok_or_else(|| "Tetra.toml: missing [package] name".to_string())?;
    let version = version.unwrap_or_else(|| "0.1.0".to_string());
    let entry = entry.unwrap_or_else(|| "src/main.tetra".to_string());
    let entry_path = PathBuf::from(&entry);
    if entry_path.is_absolute()
        || entry_path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Tetra.toml: package entry must be a relative path inside the project".to_string());
    }
    Ok(ProjectManifest {
        name,
        version,
        entry: entry_path,
        dependencies,
    })
}

fn parse_manifest_file(path: &Path) -> Result<ProjectManifest, String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("could not read '{}': {}", path.display(), e))?;
    parse_manifest_str(&text).map_err(|e| format!("{}: {}", path.display(), e))
}

fn find_project_manifest() -> Result<Option<(PathBuf, PathBuf, ProjectManifest)>, String> {
    let mut dir = env::current_dir().map_err(|e| format!("could not get current directory: {}", e))?;
    loop {
        let manifest_path = dir.join("Tetra.toml");
        if manifest_path.is_file() {
            let manifest = parse_manifest_file(&manifest_path)?;
            return Ok(Some((manifest_path, dir, manifest)));
        }
        if !dir.pop() {
            return Ok(None);
        }
    }
}

fn write_project_files(dir: &Path, name: &str) -> Result<(), String> {
    fs::create_dir_all(dir.join("src"))
        .map_err(|e| format!("could not create '{}': {}", dir.join("src").display(), e))?;
    let manifest = format!(
        "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nentry = \"src/main.tetra\"\n",
        name.replace('"', "")
    );
    let manifest_path = dir.join("Tetra.toml");
    if !manifest_path.exists() {
        fs::write(&manifest_path, manifest)
            .map_err(|e| format!("could not write '{}': {}", manifest_path.display(), e))?;
    }
    let main_path = dir.join("src/main.tetra");
    if !main_path.exists() {
        let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
        let source = format!(
            "// {} — generated by `Tetra new`\nfn main_fn() {{\n    emit_line(\"Hello from {}\");\n}}\n",
            name, escaped
        );
        fs::write(&main_path, source)
            .map_err(|e| format!("could not write '{}': {}", main_path.display(), e))?;
    }
    let gitignore_path = dir.join(".gitignore");
    if !gitignore_path.exists() {
        let _ = fs::write(&gitignore_path, "/target/\n");
    }
    Ok(())
}

fn manifest_dependency_line(dep: &Dependency) -> String {
    if let Some(path) = &dep.path {
        format!("{} = {{ path = \"{}\" }}", dep.name, path.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!(
            "{} = \"{}\"",
            dep.name,
            dep.version.clone().unwrap_or_else(|| "*".to_string())
        )
    }
}

fn update_manifest_dependencies(
    manifest_path: &Path,
    add: Option<Dependency>,
    remove_name: Option<&str>,
) -> Result<(), String> {
    let text = fs::read_to_string(manifest_path)
        .map_err(|e| format!("could not read '{}': {}", manifest_path.display(), e))?;
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    // Locate [dependencies] section.
    let mut dep_start = None;
    let mut dep_end = lines.len();
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t == "[dependencies]" {
            dep_start = Some(i);
        } else if dep_start.is_some() && t.starts_with('[') && t.ends_with(']') {
            dep_end = i;
            break;
        }
    }
    if let Some(name) = remove_name {
        if let Some(start) = dep_start {
            let before = lines.len();
            lines = lines
                .into_iter()
                .enumerate()
                .filter(|(i, l)| {
                    if *i > start && *i < dep_end {
                        let key = l.split('=').next().unwrap_or("").trim();
                        key != name
                    } else {
                        true
                    }
                })
                .map(|(_, l)| l)
                .collect();
            if lines.len() == before {
                return Err(format!("dependency `{}` not found in {}", name, manifest_path.display()));
            }
        } else {
            return Err(format!("dependency `{}` not found", name));
        }
    }
    if let Some(dep) = add {
        let line = manifest_dependency_line(&dep);
        if let Some(start) = dep_start {
            // Replace existing entry if present, else insert at end of section.
            let mut replaced = false;
            for l in lines.iter_mut().take(dep_end).skip(start + 1) {
                let key = l.split('=').next().unwrap_or("").trim();
                if key == dep.name {
                    *l = line.clone();
                    replaced = true;
                    break;
                }
            }
            if !replaced {
                lines.insert(dep_end, line);
            }
        } else {
            if !lines.is_empty() && !lines.last().map(|l| l.trim().is_empty()).unwrap_or(true) {
                lines.push(String::new());
            }
            lines.push("[dependencies]".to_string());
            lines.push(line);
        }
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    fs::write(manifest_path, out)
        .map_err(|e| format!("could not write '{}': {}", manifest_path.display(), e))
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

fn dependency_checksum(dep_dir: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    let manifest = dep_dir.join("Tetra.toml");
    let manifest_text = fs::read_to_string(&manifest)
        .map_err(|e| format!("could not read '{}': {}", manifest.display(), e))?;
    hasher.update(manifest_text.as_bytes());
    let mut files = Vec::new();
    collect_tetra_files(dep_dir, &mut files);
    files.sort();
    for f in files {
        let rel = f.strip_prefix(dep_dir).unwrap_or(&f);
        hasher.update(rel.to_string_lossy().as_bytes());
        if let Ok(content) = fs::read(&f) {
            hasher.update(&content);
        }
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn write_lockfile(project_dir: &Path) -> Result<PathBuf, String> {
    let manifest_path = project_dir.join("Tetra.toml");
    let manifest = parse_manifest_file(&manifest_path)?;
    let mut out = String::new();
    out.push_str("# Auto-generated by Tetra; do not edit.\n");
    out.push_str("lock_version = 1\n\n");
    out.push_str("[[package]]\n");
    out.push_str(&format!("name = \"{}\"\n", manifest.name));
    out.push_str(&format!("version = \"{}\"\n", manifest.version));
    out.push_str(&format!("entry = \"{}\"\n", manifest.entry.display()));
    for dep in &manifest.dependencies {
        let (source, version, checksum) = if let Some(path) = &dep.path {
            let dep_dir = if Path::new(path).is_absolute() {
                PathBuf::from(path)
            } else {
                project_dir.join(path)
            };
            let dep_dir = fs::canonicalize(&dep_dir).map_err(|e| {
                format!("could not resolve dependency `{}` path '{}': {}", dep.name, path, e)
            })?;
            let dep_manifest = parse_manifest_file(&dep_dir.join("Tetra.toml"))?;
            (
                format!("path+{}", path),
                dep_manifest.version,
                dependency_checksum(&dep_dir)?,
            )
        } else {
            (
                "registry+unresolved".to_string(),
                dep.version.clone().unwrap_or_else(|| "*".to_string()),
                "unresolved".to_string(),
            )
        };
        out.push_str("\n[[dependency]]\n");
        out.push_str(&format!("name = \"{}\"\n", dep.name));
        out.push_str(&format!("version = \"{}\"\n", version));
        out.push_str(&format!("source = \"{}\"\n", source));
        out.push_str(&format!("checksum = \"{}\"\n", checksum));
    }
    let lock_path = project_dir.join("Tetra.lock");
    fs::write(&lock_path, out)
        .map_err(|e| format!("could not write '{}': {}", lock_path.display(), e))?;
    Ok(lock_path)
}

fn cmd_add(args: &[OsString]) -> i32 {
    let mut name: Option<String> = None;
    let mut path: Option<String> = None;
    let mut version: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].to_string_lossy().to_string();
        if arg == "--path" {
            i += 1;
            if i >= args.len() {
                eprintln!("error: --path requires a directory");
                return 2;
            }
            path = Some(args[i].to_string_lossy().to_string());
        } else if let Some(rest) = arg.strip_prefix("--path=") {
            path = Some(rest.to_string());
        } else if arg == "--version" {
            i += 1;
            if i >= args.len() {
                eprintln!("error: --version requires a version");
                return 2;
            }
            version = Some(args[i].to_string_lossy().to_string());
        } else if let Some(rest) = arg.strip_prefix("--version=") {
            version = Some(rest.to_string());
        } else if arg.starts_with('-') {
            eprintln!("error: unknown option '{}'", arg);
            return 2;
        } else if name.is_none() {
            name = Some(arg);
        } else {
            eprintln!("error: unexpected argument '{}'", arg);
            return 2;
        }
        i += 1;
    }
    let name = match name {
        Some(n) => n,
        None => {
            eprintln!("error: usage: Tetra add <package> --path DIR [--version VER]");
            return 2;
        }
    };
    let project = match find_project_manifest() {
        Ok(Some((manifest_path, dir, _))) => (manifest_path, dir),
        Ok(None) => {
            eprintln!("error: no Tetra.toml found in current directory or ancestors");
            return 2;
        }
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    if path.is_none() {
        eprintln!("error: only local path dependencies are supported in this release; pass --path DIR");
        return 2;
    }
    if let Some(p) = &path {
        let dep_dir = if Path::new(p).is_absolute() {
            PathBuf::from(p)
        } else {
            project.1.join(p)
        };
        if !dep_dir.join("Tetra.toml").is_file() {
            eprintln!("error: dependency path '{}' does not contain Tetra.toml", dep_dir.display());
            return 2;
        }
    }
    let dep = Dependency {
        name: name.clone(),
        version,
        path,
    };
    if let Err(e) = update_manifest_dependencies(&project.0, Some(dep), None) {
        eprintln!("error: {}", e);
        return 2;
    }
    if let Err(e) = write_lockfile(&project.1) {
        eprintln!("error: {}", e);
        return 2;
    }
    println!("Added dependency '{}'", name);
    0
}

fn cmd_remove(args: &[OsString]) -> i32 {
    if args.len() != 1 {
        eprintln!("error: usage: Tetra remove <package>");
        return 2;
    }
    let name = args[0].to_string_lossy().to_string();
    let project = match find_project_manifest() {
        Ok(Some((manifest_path, dir, _))) => (manifest_path, dir),
        Ok(None) => {
            eprintln!("error: no Tetra.toml found in current directory or ancestors");
            return 2;
        }
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    if let Err(e) = update_manifest_dependencies(&project.0, None, Some(&name)) {
        eprintln!("error: {}", e);
        return 2;
    }
    if let Err(e) = write_lockfile(&project.1) {
        eprintln!("error: {}", e);
        return 2;
    }
    println!("Removed dependency '{}'", name);
    0
}

fn cmd_update(args: &[OsString]) -> i32 {
    if !args.is_empty() {
        eprintln!("error: usage: Tetra update");
        return 2;
    }
    let project = match find_project_manifest() {
        Ok(Some((_, dir, _))) => dir,
        Ok(None) => {
            eprintln!("error: no Tetra.toml found in current directory or ancestors");
            return 2;
        }
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    match write_lockfile(&project) {
        Ok(path) => {
            println!("Wrote {}", path.display());
            0
        }
        Err(e) => {
            eprintln!("error: {}", e);
            1
        }
    }
}

fn cmd_new(args: &[OsString]) -> i32 {
    if args.len() != 1 {
        eprintln!("error: usage: Tetra new <name>");
        return 2;
    }
    let name = args[0].to_string_lossy().to_string();
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
    {
        eprintln!("error: invalid project name '{}'", name);
        return 2;
    }
    let dir = PathBuf::from(&name);
    if dir.exists() {
        if !dir.is_dir() {
            eprintln!("error: '{}' already exists and is not a directory", dir.display());
            return 2;
        }
        let non_empty = fs::read_dir(&dir)
            .map(|mut it| it.next().is_some())
            .unwrap_or(true);
        if non_empty {
            eprintln!("error: directory '{}' already exists and is not empty", dir.display());
            return 2;
        }
    }
    if let Err(e) = write_project_files(&dir, &name) {
        eprintln!("error: {}", e);
        return 2;
    }
    println!("Created project '{}' in {}", name, dir.display());
    println!("Next steps:");
    println!("  cd {}", dir.display());
    println!("  Tetra run");
    println!("  Tetra build");
    0
}

fn cmd_init(args: &[OsString]) -> i32 {
    if args.len() > 1 {
        eprintln!("error: usage: Tetra init [name]");
        return 2;
    }
    let cwd = match env::current_dir() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: could not get current directory: {}", e);
            return 2;
        }
    };
    if cwd.join("Tetra.toml").exists() {
        eprintln!("error: Tetra.toml already exists in {}", cwd.display());
        return 2;
    }
    let name = if let Some(arg) = args.first() {
        arg.to_string_lossy().to_string()
    } else {
        cwd.file_name()
            .map(|s| s.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "tetra_project".to_string())
    };
    if let Err(e) = write_project_files(&cwd, &name) {
        eprintln!("error: {}", e);
        return 2;
    }
    println!("Initialized Tetra project '{}' in {}", name, cwd.display());
    0
}

fn cmd_run(args: &[OsString]) -> i32 {
    let mut backend = Backend::Rust;
    let mut i = 0usize;
    while i < args.len() {
        if let Some(s) = args[i].to_str() {
            if s == "--backend" {
                if i + 1 >= args.len() {
                    eprintln!("error: --backend requires rust or llvm");
                    return 2;
                }
                match parse_backend(&args[i + 1]) {
                    Ok(b) => backend = b,
                    Err(code) => return code,
                }
                i += 2;
                continue;
            }
            if let Some(rest) = s.strip_prefix("--backend=") {
                match parse_backend(&OsString::from(rest)) {
                    Ok(b) => backend = b,
                    Err(code) => return code,
                }
                i += 1;
                continue;
            }
        }
        break;
    }
    let (path, program_args): (PathBuf, Vec<OsString>) = if i >= args.len() {
        match find_project_manifest() {
            Ok(Some((_, dir, manifest))) => {
                let entry_arg: OsString = dir.join(&manifest.entry).into_os_string();
                let path = match resolve_source(&entry_arg) {
                    Ok(p) => p,
                    Err(code) => return code,
                };
                (path, Vec::new())
            }
            Ok(None) => {
                eprintln!("error: missing source file\nUsage: Tetra <file.tetra> [args...]");
                return 2;
            }
            Err(e) => {
                eprintln!("error: {}", e);
                return 2;
            }
        }
    } else {
        let path = match resolve_source(&args[i]) {
            Ok(p) => p,
            Err(code) => return code,
        };
        (path, args[i + 1..].to_vec())
    };
    let source = match read_source(&path) {
        Ok(s) => s,
        Err(code) => return code,
    };

    let program = match parse_validate(&path, &source) {
        Ok(p) => p,
        Err(diags) => {
            print_diagnostics(&source, &diags);
            return 1;
        }
    };

    let temp = match TempDir::create("run") {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: could not create secure temporary directory: {}", e);
            return 2;
        }
    };
    let bin_path = temp.path().join("program");

    if backend == Backend::Interp {
        let ir = crate::compiler::ir::lower_program(&program);
        let arg_strings: Vec<String> = program_args
            .iter()
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        match crate::compiler::ir::interp::run_program(&ir, &arg_strings) {
            Ok(result) => {
                print!("{}", result.stdout);
                eprint!("{}", result.stderr);
                return result.exit_code;
            }
            Err(message) => {
                eprintln!("error: interpreter failed for '{}':", path.display());
                eprintln!("{}", message);
                return 1;
            }
        }
    }

    match backend {
        Backend::Rust => {
            let rust_code = CodeGenerator::new().generate(&program);
            let rs_path = temp.path().join("program.rs");
            if let Err(e) = fs::write(&rs_path, &rust_code) {
                eprintln!("error: could not write generated Rust: {}", e);
                return 2;
            }
            if let Err(message) = compile_rust(&rs_path, &bin_path) {
                eprintln!("error: Rust backend compilation failed for '{}':", path.display());
                eprintln!("{}", message);
                return 1;
            }
        }
        Backend::Llvm => {
            let mut ir = crate::compiler::ir::lower_program(&program);
            crate::compiler::ir::optimize::optimize_program(&mut ir);
            let ll = match crate::compiler::llvm::emit_llvm(&ir) {
                Ok(ll) => ll,
                Err(message) => {
                    eprintln!("error: LLVM backend failed for '{}':", path.display());
                    eprintln!("{}", message);
                    return 1;
                }
            };
            let ll_path = temp.path().join("program.ll");
            if let Err(e) = fs::write(&ll_path, &ll) {
                eprintln!("error: could not write generated LLVM IR: {}", e);
                return 2;
            }
            if let Err(message) = compile_llvm(&ll_path, &bin_path) {
                eprintln!("error: LLVM backend compilation failed for '{}':", path.display());
                eprintln!("{}", message);
                return 1;
            }
        }
        Backend::Interp => {
            return 2;
        }
    }

    let status = match Command::new(&bin_path).args(&program_args).status() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: failed to execute generated program: {}", e);
            return 1;
        }
    };
    exit_status_code(status)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    Rust,
    Llvm,
    Interp,
}

fn parse_backend(arg: &OsString) -> Result<Backend, i32> {
    match arg.to_str() {
        Some("rust") => Ok(Backend::Rust),
        Some("llvm") => Ok(Backend::Llvm),
        Some("interp") | Some("interpreter") => Ok(Backend::Interp),
        _ => {
            eprintln!("error: unknown backend '{}' (expected rust or llvm)", arg.to_string_lossy());
            Err(2)
        }
    }
}

fn cmd_build(args: &[OsString]) -> i32 {
    let mut source_arg: Option<&OsString> = None;
    let mut output_arg: Option<PathBuf> = None;
    let mut backend = Backend::Rust;
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "--backend" {
            i += 1;
            if i >= args.len() {
                eprintln!("error: --backend requires rust or llvm");
                return 2;
            }
            match parse_backend(&args[i]) {
                Ok(b) => backend = b,
                Err(code) => return code,
            }
        } else if arg == "-o" || arg == "--output" {
            i += 1;
            if i >= args.len() {
                eprintln!("error: -o requires a path");
                return 2;
            }
            output_arg = Some(PathBuf::from(&args[i]));
        } else if let Some(s) = arg.to_str() {
            if let Some(rest) = s.strip_prefix("--backend=") {
                match parse_backend(&OsString::from(rest)) {
                    Ok(b) => backend = b,
                    Err(code) => return code,
                }
            } else if let Some(rest) = s.strip_prefix("-o") {
                if rest.is_empty() {
                    i += 1;
                    if i >= args.len() {
                        eprintln!("error: -o requires a path");
                        return 2;
                    }
                    output_arg = Some(PathBuf::from(&args[i]));
                } else {
                    output_arg = Some(PathBuf::from(rest));
                }
            } else if s.starts_with('-') {
                eprintln!("error: unknown option '{}'", s);
                return 2;
            } else if source_arg.is_none() {
                source_arg = Some(arg);
            } else {
                eprintln!("error: unexpected argument '{}'", s);
                return 2;
            }
        } else if source_arg.is_none() {
            source_arg = Some(arg);
        } else {
            eprintln!("error: unexpected extra argument");
            return 2;
        }
        i += 1;
    }

    let (path, project_output): (PathBuf, Option<PathBuf>) = match source_arg {
        Some(s) => match resolve_source(s) {
            Ok(p) => (p, None),
            Err(code) => return code,
        },
        None => match find_project_manifest() {
            Ok(Some((_, dir, manifest))) => {
                let entry_arg: OsString = dir.join(&manifest.entry).into_os_string();
                let p = match resolve_source(&entry_arg) {
                    Ok(p) => p,
                    Err(code) => return code,
                };
                (p, Some(dir.join("target").join(&manifest.name)))
            }
            Ok(None) => {
                eprintln!("error: missing source file\nUsage: Tetra build <file.tetra> [-o PATH]");
                return 2;
            }
            Err(e) => {
                eprintln!("error: {}", e);
                return 2;
            }
        },
    };
    let source = match read_source(&path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let program = match parse_validate(&path, &source) {
        Ok(p) => p,
        Err(diags) => {
            print_diagnostics(&source, &diags);
            return 1;
        }
    };

    // Reproducible local builds: refresh Tetra.lock when building in a project.
    if let Ok(Some((_, project_dir, _))) = find_project_manifest() {
        if let Err(e) = write_lockfile(&project_dir) {
            eprintln!("error: could not resolve project dependencies: {}", e);
            return 1;
        }
    }

    let output_path = match output_arg {
        Some(out) => out,
        None => project_output.unwrap_or_else(|| default_build_output(&path)),
    };
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(e) = fs::create_dir_all(parent) {
                eprintln!("error: could not create output directory '{}': {}", parent.display(), e);
                return 2;
            }
        }
    }

    let temp = match TempDir::create("build") {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: could not create temporary build directory: {}", e);
            return 2;
        }
    };

    match backend {
        Backend::Rust => {
            let rust_code = CodeGenerator::new().generate(&program);
            let rs_path = temp.path().join("program.rs");
            if let Err(e) = fs::write(&rs_path, &rust_code) {
                eprintln!("error: could not write generated Rust: {}", e);
                return 2;
            }
            if let Err(message) = compile_rust(&rs_path, &output_path) {
                eprintln!("error: Rust backend compilation failed for '{}':", path.display());
                eprintln!("{}", message);
                return 1;
            }
        }
        Backend::Llvm => {
            let mut ir = crate::compiler::ir::lower_program(&program);
            crate::compiler::ir::optimize::optimize_program(&mut ir);
            let ll = match crate::compiler::llvm::emit_llvm(&ir) {
                Ok(ll) => ll,
                Err(message) => {
                    eprintln!("error: LLVM backend failed for '{}':", path.display());
                    eprintln!("{}", message);
                    return 1;
                }
            };
            let ll_path = temp.path().join("program.ll");
            if let Err(e) = fs::write(&ll_path, &ll) {
                eprintln!("error: could not write generated LLVM IR: {}", e);
                return 2;
            }
            if let Err(message) = compile_llvm(&ll_path, &output_path) {
                eprintln!("error: LLVM backend compilation failed for '{}':", path.display());
                eprintln!("{}", message);
                return 1;
            }
        }
        Backend::Interp => {
            eprintln!("error: `build` requires a native backend (rust or llvm), not interp");
            return 2;
        }
    }
    println!("Built {}", output_path.display());
    0
}

fn cmd_check(args: &[OsString]) -> i32 {
    let path = if args.is_empty() {
        match find_project_manifest() {
            Ok(Some((_, dir, manifest))) => {
                let entry_arg: OsString = dir.join(&manifest.entry).into_os_string();
                match resolve_source(&entry_arg) {
                    Ok(p) => p,
                    Err(code) => return code,
                }
            }
            Ok(None) => {
                eprintln!("error: usage: Tetra check <file.tetra>");
                return 2;
            }
            Err(e) => {
                eprintln!("error: {}", e);
                return 2;
            }
        }
    } else if args.len() == 1 {
        match resolve_source(&args[0]) {
            Ok(p) => p,
            Err(code) => return code,
        }
    } else {
        eprintln!("error: usage: Tetra check <file.tetra>");
        return 2;
    };
    let source = match read_source(&path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    match parse_validate(&path, &source) {
        Ok(_) => {
            println!("check passed: {}", path.display());
            0
        }
        Err(diags) => {
            print_diagnostics(&source, &diags);
            1
        }
    }
}

fn cmd_ir(args: &[OsString]) -> i32 {
    if args.len() != 1 {
        eprintln!("error: usage: Tetra ir <file.tetra>");
        return 2;
    }
    let path = match resolve_source(&args[0]) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let source = match read_source(&path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let program = match parse_validate(&path, &source) {
        Ok(p) => p,
        Err(diags) => {
            print_diagnostics(&source, &diags);
            return 1;
        }
    };
    let ir = crate::compiler::ir::lower_program(&program);
    println!("{}", crate::compiler::ir::print_program(&ir));
    0
}

fn cmd_llvm(args: &[OsString]) -> i32 {
    if args.len() != 1 {
        eprintln!("error: usage: Tetra llvm <file.tetra>");
        return 2;
    }
    let path = match resolve_source(&args[0]) {
        Ok(p) => p,
        Err(code) => return code,
    };
    let source = match read_source(&path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let program = match parse_validate(&path, &source) {
        Ok(p) => p,
        Err(diags) => {
            print_diagnostics(&source, &diags);
            return 1;
        }
    };
    let mut ir = crate::compiler::ir::lower_program(&program);
    crate::compiler::ir::optimize::optimize_program(&mut ir);
    match crate::compiler::llvm::emit_llvm(&ir) {
        Ok(ll) => {
            print!("{}", ll);
            0
        }
        Err(message) => {
            eprintln!("error: LLVM backend failed for '{}': {}", path.display(), message);
            1
        }
    }
}

fn cmd_lint(args: &[OsString]) -> i32 {
    let mut deny_warnings = false;
    let mut source_arg: Option<&OsString> = None;
    for arg in args {
        if arg == "--deny-warnings" {
            deny_warnings = true;
        } else if let Some(s) = arg.to_str() {
            if s.starts_with('-') {
                eprintln!("error: unknown option '{}'", s);
                return 2;
            }
            if source_arg.is_some() {
                eprintln!("error: usage: Tetra lint [--deny-warnings] [file.tetra]");
                return 2;
            }
            source_arg = Some(arg);
        } else if source_arg.is_none() {
            source_arg = Some(arg);
        }
    }

    let path = match source_arg {
        Some(arg) => match resolve_source(arg) {
            Ok(p) => p,
            Err(code) => return code,
        },
        None => match find_project_manifest() {
            Ok(Some((_, dir, manifest))) => {
                let entry_arg: OsString = dir.join(&manifest.entry).into_os_string();
                match resolve_source(&entry_arg) {
                    Ok(p) => p,
                    Err(code) => return code,
                }
            }
            Ok(None) => {
                eprintln!("error: usage: Tetra lint [--deny-warnings] [file.tetra]");
                return 2;
            }
            Err(e) => {
                eprintln!("error: {}", e);
                return 2;
            }
        },
    };
    let source = match read_source(&path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let program = match parse_validate(&path, &source) {
        Ok(p) => p,
        Err(diags) => {
            print_diagnostics(&source, &diags);
            return 1;
        }
    };
    let issues = crate::compiler::lint::lint_program(&program);
    let display = path.display().to_string();
    for issue in &issues {
        let diag = Diagnostic::from_span(display.clone(), &issue.span, issue.message.clone())
            .with_code(issue.code);
        eprint!("{}", diag.render_with_severity(&source, "warning"));
    }
    if issues.is_empty() {
        println!("lint passed: {}", path.display());
        0
    } else {
        println!("{} warning(s) in {}", issues.len(), path.display());
        if deny_warnings { 1 } else { 0 }
    }
}

fn cmd_test(args: &[OsString]) -> i32 {
    let files = match collect_test_files(args) {
        Ok(f) => f,
        Err(code) => return code,
    };
    if files.is_empty() {
        println!("No Tetra tests found.");
        return 0;
    }

    let mut passed = 0usize;
    let mut failed = 0usize;
    for file in &files {
        match run_test_file(file) {
            Ok(()) => {
                passed += 1;
                println!("PASS {}", file.display());
            }
            Err(message) => {
                failed += 1;
                println!("FAIL {}", file.display());
                if !message.is_empty() {
                    eprintln!("{}", message);
                }
            }
        }
    }
    println!("\n{} passed, {} failed", passed, failed);
    if failed == 0 { 0 } else { 1 }
}

fn cmd_fmt(args: &[OsString]) -> i32 {
    if args.is_empty() {
        eprintln!("error: usage: Tetra fmt <file.tetra...> [--check]");
        return 2;
    }
    let mut check_only = false;
    let mut paths: Vec<&OsString> = Vec::new();
    for arg in args {
        if arg == "--check" {
            check_only = true;
        } else if let Some(s) = arg.to_str() {
            if s.starts_with('-') {
                eprintln!("error: unknown option '{}'", s);
                return 2;
            }
            paths.push(arg);
        } else {
            paths.push(arg);
        }
    }
    if paths.is_empty() {
        eprintln!("error: no files specified");
        return 2;
    }

    let mut changed = 0usize;
    for arg in paths {
        let path = match resolve_source(arg) {
            Ok(p) => p,
            Err(code) => return code,
        };
        let source = match read_source(&path) {
            Ok(s) => s,
            Err(code) => return code,
        };
        let formatted = format_source(&source);
        if formatted != source {
            changed += 1;
            if check_only {
                println!("would reformat: {}", path.display());
            } else if let Err(e) = fs::write(&path, &formatted) {
                eprintln!("error: could not write '{}': {}", path.display(), e);
                return 2;
            } else {
                println!("formatted: {}", path.display());
            }
        } else if !check_only {
            println!("unchanged: {}", path.display());
        }
    }
    if check_only && changed > 0 { 1 } else { 0 }
}

fn cmd_bench(args: &[OsString]) -> i32 {
    let script = match find_benchmark_script() {
        Some(s) => s,
        None => {
            eprintln!("error: could not locate benchmarks/benchmark.sh");
            eprintln!("Set TETRA_BENCH_SCRIPT to the benchmark script path.");
            return 2;
        }
    };
    match Command::new("bash").arg(&script).args(args).status() {
        Ok(status) => exit_status_code(status),
        Err(e) => {
            eprintln!("error: failed to run benchmark suite: {}", e);
            2
        }
    }
}

// ============================================================================
// Source resolution / compilation pipeline
// ============================================================================

fn resolve_source(arg: &OsString) -> Result<PathBuf, i32> {
    let raw = PathBuf::from(arg);
    if !raw.exists() {
        eprintln!("error: source file not found: {}", raw.display());
        return Err(2);
    }
    let path = match fs::canonicalize(&raw) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: could not resolve '{}': {}", raw.display(), e);
            return Err(2);
        }
    };
    if !path.is_file() {
        eprintln!("error: not a file: {}", path.display());
        return Err(2);
    }
    if path.extension().and_then(|e| e.to_str()) != Some("tetra") {
        eprintln!("error: expected a .tetra source file, got '{}'", raw.display());
        return Err(2);
    }
    Ok(path)
}

fn read_source(path: &Path) -> Result<String, i32> {
    match fs::read_to_string(path) {
        Ok(s) => Ok(s),
        Err(e) => {
            eprintln!("error: could not read '{}': {}", path.display(), e);
            Err(2)
        }
    }
}

fn parse_validate(
    path: &Path,
    source: &str,
) -> Result<crate::compiler::parser::ast::Program, Vec<Diagnostic>> {
    let display = path.display().to_string();
    let mut diagnostics = Vec::new();

    // Tokenize first so lexer errors are reported with their real location.
    let mut lexer = Lexer::new(source);
    if let Err(err) = lexer.tokenize() {
        diagnostics.push(lex_error_to_diagnostic(&display, &err));
        return Err(diagnostics);
    }

    let mut parser = Parser::new(source);
    let program = match parser.parse_program() {
        Ok(p) => p,
        Err(errors) => {
            for err in &errors {
                diagnostics.push(Diagnostic::from_span(
                    display.clone(),
                    err.span(),
                    err.to_string(),
                ));
            }
            return Err(diagnostics);
        }
    };
    let program = match crate::compiler::modules::expand_imports(path, program) {
        Ok(p) => p,
        Err(err) => {
            diagnostics.push(Diagnostic::new(err.file, err.line, err.column, err.message));
            return Err(diagnostics);
        }
    };

    // Span-aware phase semantic validation.
    for issue in analyze_program(&program) {
        diagnostics.push(
            Diagnostic::from_span(display.clone(), &issue.span, issue.message)
                .with_code(issue.code),
        );
    }
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    // Existing type checker (type checking + remaining phase checks).
    let mut checker = TypeChecker::new();
    if let Err(err) = checker.check_program(&program) {
        let diag = match checker.error_spans.first().and_then(|s| s.as_ref()) {
            Some(span) => Diagnostic::from_span(display, span, err.to_string()),
            None => Diagnostic::new(display, 1, 1, err.to_string()),
        };
        diagnostics.push(diag);
        return Err(diagnostics);
    }

    Ok(program)
}

fn lex_error_to_diagnostic(file: &str, err: &LexError) -> Diagnostic {
    let (line, column) = match err {
        LexError::UnexpectedChar { line, column, .. }
        | LexError::InvalidNumber { line, column, .. }
        | LexError::UnterminatedString { line, column }
        | LexError::UnterminatedChar { line, column }
        | LexError::InvalidEscapeSequence { line, column, .. }
        | LexError::InvalidPhaseAnnotation { line, column, .. }
        | LexError::UnexpectedEOF { line, column, .. } => (*line, *column),
    };
    Diagnostic::new(file, line, column, err.to_string())
}

fn print_diagnostics(source: &str, diagnostics: &[Diagnostic]) {
    for diag in diagnostics {
        eprint!("{}", diag.render(source));
    }
}

fn compile_rust(rs_path: &Path, bin_path: &Path) -> Result<(), String> {
    let rustc = find_rustc()?;
    let output = Command::new(&rustc)
        .arg("--edition")
        .arg("2021")
        .arg("-O")
        .arg("-A")
        .arg("warnings")
        .arg("-A")
        .arg("arithmetic_overflow")
        .arg("--crate-name")
        .arg("tetra_program")
        .arg(rs_path)
        .arg("-o")
        .arg(bin_path)
        .output()
        .map_err(|e| format!("failed to invoke rustc ({}): {}", rustc.display(), e))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(stderr.trim_end().to_string())
    }
}

fn compile_llvm(ll_path: &Path, bin_path: &Path) -> Result<(), String> {
    let clang = find_clang()?;
    let output = Command::new(&clang)
        .arg("-O2")
        .arg("-Wno-override-module")
        .arg("-x")
        .arg("ir")
        .arg(ll_path)
        .arg("-o")
        .arg(bin_path)
        .output()
        .map_err(|e| format!("failed to invoke clang ({}): {}", clang.display(), e))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(stderr.trim_end().to_string())
    }
}

fn find_clang() -> Result<PathBuf, String> {
    if let Some(explicit) = env::var_os("CLANG") {
        let path = PathBuf::from(explicit);
        if works(&path) {
            return Ok(path);
        }
        return Err(format!("CLANG='{}' is not executable", path.display()));
    }
    let mut candidates = vec![
        PathBuf::from("clang"),
        PathBuf::from("/usr/bin/clang"),
        PathBuf::from("/usr/local/bin/clang"),
        PathBuf::from("/data/data/com.termux/files/usr/bin/clang"),
    ];
    if let Some(home) = env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join("android-sdk/ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/clang"));
    }
    for candidate in candidates {
        if works(&candidate) {
            return Ok(candidate);
        }
    }
    Err("could not find clang (optional LLVM backend requires clang or llc+linker)".to_string())
}

fn find_rustc() -> Result<PathBuf, String> {
    if let Some(explicit) = env::var_os("RUSTC") {
        let path = PathBuf::from(explicit);
        if works(&path) {
            return Ok(path);
        }
        return Err(format!("RUSTC='{}' is not executable", path.display()));
    }
    let mut candidates = vec![PathBuf::from("rustc")];
    if let Some(home) = env::var_os("HOME") {
        candidates.push(PathBuf::from(home).join(".cargo/bin/rustc"));
    }
    candidates.push(PathBuf::from("/usr/bin/rustc"));
    candidates.push(PathBuf::from("/usr/local/bin/rustc"));
    for candidate in candidates {
        if works(&candidate) {
            return Ok(candidate);
        }
    }
    Err("could not find rustc (install Rust or set RUSTC)".to_string())
}

fn works(program: &Path) -> bool {
    Command::new(program)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn exit_status_code(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    1
}

fn default_build_output(source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .map(|s| s.to_os_string())
        .unwrap_or_else(|| OsString::from("tetra_program"));
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if can_execute_in(&cwd) {
        cwd.join(&stem)
    } else {
        let root = executable_temp_root();
        root.join("tetra-build").join(&stem)
    }
}

// ============================================================================
// Temporary directories
// ============================================================================

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn create(prefix: &str) -> io::Result<Self> {
        let root = executable_temp_root();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pid = std::process::id();
        for _ in 0..100 {
            let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("tetra-{}-{}-{}-{}", prefix, pid, nanos, n));
            match fs::create_dir(&path) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o700));
                    }
                    return Ok(Self { path });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "could not allocate a unique temporary directory",
        ))
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn executable_temp_root() -> PathBuf {
    let mut candidates = vec![env::temp_dir()];
    #[cfg(unix)]
    candidates.push(PathBuf::from("/tmp"));
    for dir in &candidates {
        if can_execute_in(dir) {
            return dir.clone();
        }
    }
    env::temp_dir()
}

fn can_execute_in(dir: &Path) -> bool {
    let probe = dir.join(format!(
        ".tetra-exec-probe-{}-{}",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    if fs::write(&probe, b"#!/bin/sh\nexit 0\n").is_err() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&probe, fs::Permissions::from_mode(0o700));
    }
    let ok = Command::new(&probe)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let _ = fs::remove_file(&probe);
    ok
}

// ============================================================================
// Test runner / formatter / benchmark discovery
// ============================================================================

fn collect_test_files(args: &[OsString]) -> Result<Vec<PathBuf>, i32> {
    let mut files = Vec::new();
    if args.is_empty() {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let local = cwd.join("tests/tetra");
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/tetra");
        let in_project = cwd.join("Tetra.toml").is_file();
        let dir = if local.is_dir() {
            Some(local)
        } else if !in_project && manifest.is_dir() {
            Some(manifest)
        } else {
            None
        };
        if let Some(dir) = dir {
            collect_tetra_files(&dir, &mut files);
        }
    } else {
        for arg in args {
            let raw = PathBuf::from(arg);
            if !raw.exists() {
                eprintln!("error: test path not found: {}", raw.display());
                return Err(2);
            }
            if raw.is_dir() {
                collect_tetra_files(&raw, &mut files);
            } else {
                files.push(raw);
            }
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn collect_tetra_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_tetra_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("tetra") {
            out.push(path);
        }
    }
}

fn run_test_file(path: &Path) -> Result<(), String> {
    let path = fs::canonicalize(path).map_err(|e| format!("cannot resolve: {}", e))?;
    let source = fs::read_to_string(&path).map_err(|e| format!("cannot read: {}", e))?;
    let program = parse_validate(&path, &source).map_err(|diags| {
        diags
            .iter()
            .map(|d| d.render(&source))
            .collect::<Vec<_>>()
            .join("")
    })?;
    let rust_code = CodeGenerator::new().generate(&program);
    let temp = TempDir::create("test").map_err(|e| format!("temp dir: {}", e))?;
    let rs_path = temp.path().join("program.rs");
    let bin_path = temp.path().join("program");
    fs::write(&rs_path, &rust_code).map_err(|e| format!("write generated Rust: {}", e))?;
    compile_rust(&rs_path, &bin_path)?;

    let output = Command::new(&bin_path)
        .output()
        .map_err(|e| format!("execute: {}", e))?;
    let expected_exit = parse_expect_exit(&source).unwrap_or(0);
    let actual_exit = output.status.code().unwrap_or(1);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    let mut failures = Vec::new();
    if actual_exit != expected_exit {
        failures.push(format!(
            "expected exit {}, got {}\nstdout:\n{}\nstderr:\n{}",
            expected_exit, actual_exit, stdout, stderr
        ));
    }
    for expected in parse_expected_stdout(&source) {
        if !stdout.contains(&expected) {
            failures.push(format!(
                "expected stdout to contain {:?}\nactual stdout:\n{}",
                expected, stdout
            ));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

fn parse_expect_exit(source: &str) -> Option<i32> {
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("// @expect-exit:") {
            if let Ok(code) = rest.trim().parse::<i32>() {
                return Some(code);
            }
        }
    }
    None
}

fn parse_expected_stdout(source: &str) -> Vec<String> {
    let mut expected = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("// @expect-stdout:") {
            expected.push(rest.trim().to_string());
        }
    }
    expected
}

pub(crate) fn format_source(source: &str) -> String {
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = normalized
        .split('\n')
        .map(|line| line.trim_end_matches([' ', '\t']).to_string())
        .collect();
    while lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        lines.pop();
    }

    // Collapse runs of blank lines to a single blank line and re-indent lines
    // using brace depth while ignoring braces in strings/comments.
    let mut out_lines: Vec<String> = Vec::new();
    let mut blank_run = 0usize;
    let mut depth: usize = 0;
    let mut in_block_comment = false;

    for line in lines {
        if line.is_empty() {
            blank_run += 1;
            if blank_run <= 1 {
                out_lines.push(String::new());
            }
            continue;
        }
        blank_run = 0;
        let trimmed = line.trim_start();
        let mut scan = trimmed.chars().peekable();
        let mut opens = 0usize;
        let mut closes = 0usize;
        let mut in_string = false;
        let mut in_char = false;
        let mut escape = false;
        let mut prev = '\0';
        while let Some(c) = scan.next() {
            if in_block_comment {
                if prev == '*' && c == '/' {
                    in_block_comment = false;
                }
                prev = c;
                continue;
            }
            if in_string {
                if escape {
                    escape = false;
                } else if c == '\\' {
                    escape = true;
                } else if c == '"' {
                    in_string = false;
                }
                prev = c;
                continue;
            }
            if in_char {
                if escape {
                    escape = false;
                } else if c == '\\' {
                    escape = true;
                } else if c == '\'' {
                    in_char = false;
                }
                prev = c;
                continue;
            }
            if prev == '/' && c == '/' {
                break; // line comment
            }
            if prev == '/' && c == '*' {
                in_block_comment = true;
                prev = c;
                continue;
            }
            match c {
                '"' => in_string = true,
                '\'' => in_char = true,
                '{' => opens += 1,
                '}' => closes += 1,
                _ => {}
            }
            prev = c;
        }
        let starts_with_close = trimmed.starts_with('}');
        let indent_level = if starts_with_close {
            depth.saturating_sub(1)
        } else {
            depth
        };
        let is_comment_only = trimmed.starts_with("//") || trimmed.starts_with("/*") || in_block_comment;
        let content = if is_comment_only {
            trimmed.to_string()
        } else {
            trimmed.to_string()
        };
        let formatted = format!("{}{}", "    ".repeat(indent_level), content);
        out_lines.push(formatted);

        if opens >= closes {
            depth += opens - closes;
        } else {
            depth = depth.saturating_sub(closes - opens);
        }
    }

    let mut out = out_lines.join("\n");
    out.push('\n');
    out
}

fn find_benchmark_script() -> Option<PathBuf> {
    if let Some(explicit) = env::var_os("TETRA_BENCH_SCRIPT") {
        let p = PathBuf::from(explicit);
        if p.is_file() {
            return Some(p);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd.join("benchmarks/benchmark.sh"));
        let mut dir = cwd;
        for _ in 0..4 {
            if !dir.pop() {
                break;
            }
            candidates.push(dir.join("benchmarks/benchmark.sh"));
        }
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("benchmarks/benchmark.sh"));
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_indents_blocks_and_preserves_strings() {
        let src = "fn main_fn() {\nlet x = \"a { b }\";\nif (x == x) {\nemit_line(x);\n}\n}\n";
        let out = format_source(src);
        assert_eq!(
            out,
            "fn main_fn() {\n    let x = \"a { b }\";\n    if (x == x) {\n        emit_line(x);\n    }\n}\n"
        );
        assert_eq!(format_source(&out), out);
    }

    #[test]
    fn format_normalizes_trailing_whitespace_and_newline() {
        let src = "fn main_fn() {   \r\n    return;  \r\n}\r\n\r\n\r\n\r\n";
        let out = format_source(src);
        assert_eq!(out, "fn main_fn() {\n    return;\n}\n");
    }

    #[test]
    fn parses_project_manifest() {
        let m = parse_manifest_str(
            "[package]\nname = \"demo\"\nversion = \"1.2.3\"\nentry = \"src/main.tetra\"\n",
        )
        .unwrap();
        assert_eq!(m.name, "demo");
        assert_eq!(m.version, "1.2.3");
        assert_eq!(m.entry, PathBuf::from("src/main.tetra"));
    }

    #[test]
    fn parses_manifest_dependencies() {
        let m = parse_manifest_str(
            "[package]\nname = \"app\"\n[dependencies]\nlib = { path = \"../lib\" }\nserde = \"1.0\"\n",
        )
        .unwrap();
        assert_eq!(m.dependencies.len(), 2);
        assert_eq!(m.dependencies[0].name, "lib");
        assert_eq!(m.dependencies[0].path.as_deref(), Some("../lib"));
        assert_eq!(m.dependencies[1].version.as_deref(), Some("1.0"));
    }

    #[test]
    fn manifest_rejects_parent_entry() {
        let err = parse_manifest_str("[package]\nname = \"demo\"\nentry = \"../evil.tetra\"\n")
            .unwrap_err();
        assert!(err.contains("relative path"));
    }

    #[test]
    fn expect_directives_are_parsed() {
        let src = "// @expect-exit: 7\n// @expect-stdout: hello\nfn main_fn() {}\n";
        assert_eq!(parse_expect_exit(src), Some(7));
        assert_eq!(parse_expected_stdout(src), vec!["hello".to_string()]);
    }
}
