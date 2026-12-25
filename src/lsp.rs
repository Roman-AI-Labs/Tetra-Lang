//! Minimal Language Server Protocol (LSP) implementation for Tetra.
//!
//! Supports initialize/shutdown, document sync with diagnostics, hover,
//! go-to-definition, document symbols, basic completion, and formatting over
//! stdio using JSON-RPC 2.0 with Content-Length framing.

use std::collections::HashMap;
use std::io::{self, BufRead, Read, Write};

use serde_json::{json, Value};

use crate::compiler::diagnostics::Diagnostic;
use crate::compiler::lexer::Lexer;
use crate::compiler::parser::Parser;
use crate::compiler::semantic::analyze_program;
use crate::compiler::typechecker::TypeChecker;

pub fn run_lsp() -> i32 {
    let stdin = io::stdin();
    let mut reader = io::BufReader::new(stdin.lock());
    let stdout = io::stdout();
    let mut writer = stdout.lock();
    let mut docs: HashMap<String, String> = HashMap::new();
    let mut shutdown_requested = false;

    loop {
        let message = match read_message(&mut reader) {
            Ok(Some(m)) => m,
            Ok(None) => break,
            Err(e) => {
                eprintln!("Tetra LSP read error: {}", e);
                break;
            }
        };
        let method = message.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let id = message.get("id").cloned();

        if method == "exit" {
            return if shutdown_requested { 0 } else { 1 };
        }
        if method == "shutdown" {
            shutdown_requested = true;
            if let Some(id) = id {
                let _ = write_message(&mut writer, json!({"jsonrpc": "2.0", "id": id, "result": Value::Null}));
            }
            continue;
        }

        match method {
            "initialize" => {
                let result = json!({
                    "capabilities": {
                        "textDocumentSync": 1,
                        "hoverProvider": true,
                        "definitionProvider": true,
                        "documentSymbolProvider": true,
                        "completionProvider": {"triggerCharacters": [".", ":"]},
                        "documentFormattingProvider": true
                    },
                    "serverInfo": {"name": "tetra-lsp", "version": env!("CARGO_PKG_VERSION")}
                });
                if let Some(id) = id {
                    let _ = write_message(&mut writer, json!({"jsonrpc": "2.0", "id": id, "result": result}));
                }
            }
            "initialized" => {}
            "textDocument/didOpen" => {
                if let Some(params) = message.get("params") {
                    if let (Some(uri), Some(text)) = (
                        params.pointer("/textDocument/uri").and_then(|v| v.as_str()),
                        params.pointer("/textDocument/text").and_then(|v| v.as_str()),
                    ) {
                        docs.insert(uri.to_string(), text.to_string());
                        publish_diagnostics(&mut writer, uri, text);
                    }
                }
            }
            "textDocument/didChange" => {
                if let Some(params) = message.get("params") {
                    if let Some(uri) = params.pointer("/textDocument/uri").and_then(|v| v.as_str()) {
                        if let Some(changes) = params.get("contentChanges").and_then(|c| c.as_array()) {
                            if let Some(text) = changes
                                .last()
                                .and_then(|c| c.get("text"))
                                .and_then(|t| t.as_str())
                            {
                                docs.insert(uri.to_string(), text.to_string());
                                publish_diagnostics(&mut writer, uri, text);
                            }
                        }
                    }
                }
            }
            "textDocument/didSave" => {
                if let Some(params) = message.get("params") {
                    if let Some(uri) = params.pointer("/textDocument/uri").and_then(|v| v.as_str()) {
                        if let Some(text) = params.get("text").and_then(|t| t.as_str()) {
                            docs.insert(uri.to_string(), text.to_string());
                        }
                        if let Some(text) = docs.get(uri).cloned() {
                            publish_diagnostics(&mut writer, uri, &text);
                        }
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(params) = message.get("params") {
                    if let Some(uri) = params.pointer("/textDocument/uri").and_then(|v| v.as_str()) {
                        docs.remove(uri);
                    }
                }
            }
            "textDocument/hover" => {
                let result = handle_hover(&docs, &message);
                if let Some(id) = id {
                    let _ = write_message(&mut writer, json!({"jsonrpc": "2.0", "id": id, "result": result}));
                }
            }
            "textDocument/definition" => {
                let result = handle_definition(&docs, &message);
                if let Some(id) = id {
                    let _ = write_message(&mut writer, json!({"jsonrpc": "2.0", "id": id, "result": result}));
                }
            }
            "textDocument/documentSymbol" => {
                let result = handle_document_symbols(&docs, &message);
                if let Some(id) = id {
                    let _ = write_message(&mut writer, json!({"jsonrpc": "2.0", "id": id, "result": result}));
                }
            }
            "textDocument/completion" => {
                let result = handle_completion(&docs, &message);
                if let Some(id) = id {
                    let _ = write_message(&mut writer, json!({"jsonrpc": "2.0", "id": id, "result": result}));
                }
            }
            "textDocument/formatting" => {
                let result = handle_formatting(&docs, &message);
                if let Some(id) = id {
                    let _ = write_message(&mut writer, json!({"jsonrpc": "2.0", "id": id, "result": result}));
                }
            }
            _ => {
                // Unknown request: return MethodNotFound for requests with an id.
                if let Some(id) = id {
                    let _ = write_message(&mut writer, json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {"code": -32601, "message": format!("Method not found: {}", method)}
                    }));
                }
            }
        }
    }
    0
}

fn read_message<R: BufRead>(reader: &mut R) -> io::Result<Option<Value>> {
    let mut content_length: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse::<usize>().ok();
            }
        }
    }
    let len = match content_length {
        Some(l) => l,
        None => return Ok(None),
    };
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    let value: Value = serde_json::from_slice(&buf)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some(value))
}

fn write_message<W: Write>(writer: &mut W, value: Value) -> io::Result<()> {
    let body = serde_json::to_string(&value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    writer.flush()
}

fn analyze_diagnostics(text: &str) -> Vec<Value> {
    let mut diagnostics = Vec::new();
    let mut lexer = Lexer::new(text);
    if let Err(err) = lexer.tokenize() {
        let (line, col) = lexer_error_position(&err);
        diagnostics.push(diag_json(line, col, err.to_string(), "lex", 1));
        return diagnostics;
    }
    let mut parser = Parser::new(text);
    let program = match parser.parse_program() {
        Ok(p) => p,
        Err(errors) => {
            for err in errors {
                let span = err.span();
                diagnostics.push(diag_json(
                    span.line,
                    span.column,
                    err.to_string(),
                    "parse",
                    1,
                ));
            }
            return diagnostics;
        }
    };
    for issue in analyze_program(&program) {
        diagnostics.push(diag_json(
            issue.span.line,
            issue.span.column,
            issue.message,
            issue.code,
            1,
        ));
    }
    let mut checker = TypeChecker::new();
    if let Err(err) = checker.check_program(&program) {
        let (line, col) = checker
            .error_spans
            .first()
            .and_then(|s| s.as_ref())
            .map(|s| (s.line, s.column))
            .unwrap_or((1, 1));
        diagnostics.push(diag_json(line, col, err.to_string(), "type", 1));
    }
    diagnostics
}

fn lexer_error_position(err: &crate::compiler::lexer::error::LexError) -> (usize, usize) {
    use crate::compiler::lexer::error::LexError;
    match err {
        LexError::UnexpectedChar { line, column, .. }
        | LexError::InvalidNumber { line, column, .. }
        | LexError::UnterminatedString { line, column }
        | LexError::UnterminatedChar { line, column }
        | LexError::InvalidEscapeSequence { line, column, .. }
        | LexError::InvalidPhaseAnnotation { line, column, .. }
        | LexError::UnexpectedEOF { line, column, .. } => (*line, *column),
    }
}

fn diag_json(line: usize, column: usize, message: String, code: &str, severity: u32) -> Value {
    let line0 = line.saturating_sub(1) as u64;
    let col0 = column.saturating_sub(1) as u64;
    json!({
        "range": {
            "start": {"line": line0, "character": col0},
            "end": {"line": line0, "character": col0 + 1}
        },
        "severity": severity,
        "code": code,
        "source": "tetra",
        "message": message
    })
}

fn publish_diagnostics<W: Write>(writer: &mut W, uri: &str, text: &str) {
    let diagnostics = analyze_diagnostics(text);
    let _ = write_message(
        writer,
        json!({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {"uri": uri, "diagnostics": diagnostics}
        }),
    );
}

fn uri_text<'m, 'd>(docs: &'d HashMap<String, String>, message: &'m Value) -> Option<(&'m str, &'d str)> {
    let uri = message.pointer("/params/textDocument/uri")?.as_str()?;
    let text = docs.get(uri)?;
    Some((uri, text))
}

fn word_at(text: &str, line0: usize, char0: usize) -> Option<(String, usize)> {
    let line = text.lines().nth(line0)?;
    let chars: Vec<char> = line.chars().collect();
    if chars.is_empty() {
        return None;
    }
    let mut idx = char0.min(chars.len().saturating_sub(1));
    while idx > 0 && !(chars[idx].is_alphanumeric() || chars[idx] == '_') {
        idx -= 1;
    }
    if !(chars[idx].is_alphanumeric() || chars[idx] == '_') {
        return None;
    }
    let mut start = idx;
    while start > 0 && (chars[start - 1].is_alphanumeric() || chars[start - 1] == '_') {
        start -= 1;
    }
    let mut end = idx;
    while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '_') {
        end += 1;
    }
    Some((chars[start..end].iter().collect(), start))
}

fn handle_hover(docs: &HashMap<String, String>, message: &Value) -> Value {
    let Some((_, text)) = uri_text(docs, message) else {
        return Value::Null;
    };
    let line = message.pointer("/params/position/line").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let character = message.pointer("/params/position/character").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let Some((word, _)) = word_at(text, line, character) else {
        return Value::Null;
    };
    let mut hover = None;
    if let Ok(program) = Parser::new(text).parse_program() {
        for item in &program.items {
            let info = match &item.node {
                crate::compiler::parser::ast::Item::Fn(f) => Some((format!("fn {}", f.name.name), "function")),
                crate::compiler::parser::ast::Item::Struct(s) => Some((format!("struct {}", s.name.name), "struct")),
                crate::compiler::parser::ast::Item::Enum(e) => Some((format!("enum {}", e.name.name), "enum")),
                crate::compiler::parser::ast::Item::Const(c) => Some((format!("const {}", c.name.name), "constant")),
                _ => None,
            };
            if let Some((label, kind)) = info {
                if label.ends_with(&word) {
                    hover = Some(format!("```tetra\n{}\n```\nTetra {}", label, kind));
                    break;
                }
            }
        }
    }
    if hover.is_none() {
        const BUILTINS: &[&str] = &[
            "emit_u64", "emit_str", "emit_line", "emit_stderr", "exit", "args_count",
            "args_get", "now_ns", "phase_get", "phase_transition", "phase_write",
            "phase_read", "fold_scalar", "unfold_scalar", "folded_observe", "u64_to_f64",
        ];
        if BUILTINS.contains(&word.as_str()) {
            hover = Some(format!("```tetra\n{}()\n```\nTetra builtin", word));
        }
    }
    match hover {
        Some(contents) => json!({"contents": {"kind": "markdown", "value": contents}}),
        None => Value::Null,
    }
}

fn handle_definition(docs: &HashMap<String, String>, message: &Value) -> Value {
    let Some((uri, text)) = uri_text(docs, message) else {
        return Value::Null;
    };
    let line = message.pointer("/params/position/line").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let character = message.pointer("/params/position/character").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let Some((word, _)) = word_at(text, line, character) else {
        return Value::Null;
    };
    if let Ok(program) = Parser::new(text).parse_program() {
        for item in &program.items {
            let name_span = match &item.node {
                crate::compiler::parser::ast::Item::Fn(f) => Some(&f.name.span),
                crate::compiler::parser::ast::Item::Struct(s) => Some(&s.name.span),
                crate::compiler::parser::ast::Item::Enum(e) => Some(&e.name.span),
                crate::compiler::parser::ast::Item::Const(c) => Some(&c.name.span),
                _ => None,
            };
            if let Some(span) = name_span {
                let name = match &item.node {
                    crate::compiler::parser::ast::Item::Fn(f) => &f.name.name,
                    crate::compiler::parser::ast::Item::Struct(s) => &s.name.name,
                    crate::compiler::parser::ast::Item::Enum(e) => &e.name.name,
                    crate::compiler::parser::ast::Item::Const(c) => &c.name.name,
                    _ => "",
                };
                if name == &word {
                    let l = span.line.saturating_sub(1) as u64;
                    let c = span.column.saturating_sub(1) as u64;
                    return json!({
                        "uri": uri,
                        "range": {
                            "start": {"line": l, "character": c},
                            "end": {"line": l, "character": c + name.len() as u64}
                        }
                    });
                }
            }
        }
    }
    Value::Null
}

fn handle_document_symbols(docs: &HashMap<String, String>, message: &Value) -> Value {
    let Some((_, text)) = uri_text(docs, message) else {
        return json!([]);
    };
    let mut out = Vec::new();
    if let Ok(program) = Parser::new(text).parse_program() {
        for item in &program.items {
            let (name, span, kind) = match &item.node {
                crate::compiler::parser::ast::Item::Fn(f) => (f.name.name.clone(), &f.name.span, 12),
                crate::compiler::parser::ast::Item::Struct(s) => (s.name.name.clone(), &s.name.span, 23),
                crate::compiler::parser::ast::Item::Enum(e) => (e.name.name.clone(), &e.name.span, 10),
                crate::compiler::parser::ast::Item::Const(c) => (c.name.name.clone(), &c.name.span, 14),
                _ => continue,
            };
            let l = span.line.saturating_sub(1) as u64;
            let c = span.column.saturating_sub(1) as u64;
            out.push(json!({
                "name": name,
                "kind": kind,
                "range": {"start": {"line": l, "character": c}, "end": {"line": l, "character": c + name.len() as u64}},
                "selectionRange": {"start": {"line": l, "character": c}, "end": {"line": l, "character": c + name.len() as u64}}
            }));
        }
    }
    Value::Array(out)
}

fn handle_completion(docs: &HashMap<String, String>, message: &Value) -> Value {
    let mut labels: Vec<String> = vec![
        "fn", "struct", "enum", "impl", "let", "mut", "const", "if", "else", "while",
        "for", "loop", "return", "break", "continue", "match", "superpose", "fold",
        "unfold", "jump", "transition", "emit_u64", "emit_str", "emit_line", "exit",
        "args_count", "args_get", "now_ns", "phase_get", "phase_transition",
        "phase_write", "phase_read", "fold_scalar", "unfold_scalar",
    ]
    .into_iter()
    .map(|s| s.to_string())
    .collect();
    if let Some((_, text)) = uri_text(docs, message) {
        let mut word = String::new();
        for ch in text.chars() {
            if ch.is_alphanumeric() || ch == '_' {
                word.push(ch);
            } else {
                if !word.is_empty() && word.len() > 1 && !labels.contains(&word) {
                    labels.push(word.clone());
                }
                word.clear();
            }
        }
        if !word.is_empty() && word.len() > 1 && !labels.contains(&word) {
            labels.push(word);
        }
    }
    let items: Vec<Value> = labels
        .into_iter()
        .map(|l| json!({"label": l, "kind": 1}))
        .collect();
    json!(items)
}

fn handle_formatting(docs: &HashMap<String, String>, message: &Value) -> Value {
    let Some((_, text)) = uri_text(docs, message) else {
        return json!([]);
    };
    let formatted = crate::cli::format_source(text);
    if formatted == text {
        return json!([]);
    }
    let line_count = text.lines().count() as u64;
    let last_len = text.lines().last().map(|l| l.chars().count()).unwrap_or(0) as u64;
    json!([{
        "range": {
            "start": {"line": 0, "character": 0},
            "end": {"line": line_count.saturating_sub(1), "character": last_len}
        },
        "newText": formatted
    }])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyzes_valid_and_invalid_documents() {
        let ok = analyze_diagnostics("fn main_fn() { emit_u64(1); }");
        assert!(ok.is_empty());
        let bad = analyze_diagnostics("fn main_fn() { let x = ; }");
        assert!(!bad.is_empty());
        assert_eq!(bad[0]["severity"], 1);
    }

    #[test]
    fn word_at_finds_identifier() {
        let text = "fn hello_world() {}\n";
        let (word, start) = word_at(text, 0, 5).unwrap();
        assert_eq!(word, "hello_world");
        assert_eq!(start, 3);
    }

    #[test]
    fn document_symbols_lists_items() {
        let mut docs = HashMap::new();
        docs.insert(
            "file:///a.tetra".to_string(),
            "fn foo() {}\nstruct Point { x: u64 };\n".to_string(),
        );
        let msg = json!({"params": {"textDocument": {"uri": "file:///a.tetra"}}});
        let symbols = handle_document_symbols(&docs, &msg);
        let arr = symbols.as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(arr[0]["name"], "foo");
        assert_eq!(arr[1]["name"], "Point");
    }
}
