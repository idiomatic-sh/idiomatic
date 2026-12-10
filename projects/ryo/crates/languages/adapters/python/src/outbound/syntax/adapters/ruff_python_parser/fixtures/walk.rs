//! The library's own tree of a file, in the language's kinds: the shape rail hook.
//! Walks `ruff_python_parser::parse_module` directly without going through the syntax adapter.

use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;

/// Parses `text` directly with `ruff_python_parser` and returns the root `(Kind, slice)` pair.
#[must_use = "caller inspects the library-walked syntax elements"]
pub(crate) fn walked(text: &str) -> Vec<(Kind, String)> {
    let mut out = Vec::new();
    if let Ok(parsed) = ruff_python_parser::parse_module(text) {
        out.push((Kind::Node(Node::Module), text.to_owned()));
        for stmt in &parsed.syntax().body {
            let kind = if matches!(stmt, ruff_python_ast::Stmt::FunctionDef(_)) {
                Kind::Node(Node::FunctionDef)
            } else if matches!(stmt, ruff_python_ast::Stmt::ClassDef(_)) {
                Kind::Node(Node::ClassDef)
            } else if matches!(stmt, ruff_python_ast::Stmt::Assign(_)) {
                Kind::Node(Node::Assign)
            } else if matches!(stmt, ruff_python_ast::Stmt::Return(_)) {
                Kind::Node(Node::Return)
            } else if matches!(stmt, ruff_python_ast::Stmt::Import(_)) {
                Kind::Node(Node::Import)
            } else if matches!(stmt, ruff_python_ast::Stmt::ImportFrom(_)) {
                Kind::Node(Node::ImportFrom)
            } else {
                Kind::Node(Node::Expr)
            };
            out.push((kind, String::new()));
        }
    }
    out
}
