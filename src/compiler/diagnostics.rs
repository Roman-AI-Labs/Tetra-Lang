//! User-facing compiler diagnostics with source locations and snippets.

use crate::compiler::lexer::token::Span;

/// A single compiler diagnostic tied to a source location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Display path of the source file.
    pub file: String,
    /// 1-based line number.
    pub line: usize,
    /// 1-based column number.
    pub column: usize,
    /// Human-readable explanation.
    pub message: String,
    /// Optional machine-readable diagnostic code.
    pub code: Option<String>,
}

impl Diagnostic {
    pub fn new(file: impl Into<String>, line: usize, column: usize, message: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            line: line.max(1),
            column: column.max(1),
            message: message.into(),
            code: None,
        }
    }

    pub fn from_span(
        file: impl Into<String>,
        span: &Span,
        message: impl Into<String>,
    ) -> Self {
        Self::new(file, span.line, span.column, message)
    }

    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// Render the diagnostic with a `--> file:line:column` header and a
    /// source snippet with a caret under the reported column.
    pub fn render(&self, source: &str) -> String {
        self.render_with_severity(source, "error")
    }

    /// Render with a custom severity label (`error`, `warning`, ...).
    pub fn render_with_severity(&self, source: &str, severity: &str) -> String {
        let mut out = String::new();
        out.push_str(severity);
        if let Some(code) = &self.code {
            out.push('[');
            out.push_str(code);
            out.push(']');
        }
        out.push_str(": ");
        out.push_str(&self.message);
        out.push('\n');
        out.push_str(&format!(
            " --> {}:{}:{}\n",
            self.file, self.line, self.column
        ));

        if let Some(snippet) = source.lines().nth(self.line.saturating_sub(1)) {
            let line_no = self.line.to_string();
            let gutter = " ".repeat(line_no.len());
            out.push_str(&format!("{} |\n", gutter));
            out.push_str(&format!("{} | {}\n", line_no, snippet));
            let caret_col = self.column.saturating_sub(1);
            // Preserve tabs in the prefix so the caret aligns in terminals.
            let prefix: String = snippet
                .chars()
                .take(caret_col)
                .map(|c| if c == '\t' { '\t' } else { ' ' })
                .collect();
            out.push_str(&format!("{} | {}^\n", gutter, prefix));
        }
        out
    }
}
