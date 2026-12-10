//! The library's own tree of a file, in the language's kinds: the shape rail hook.
//! Walks `oxc_parser::Parser` directly without going through the syntax adapter.

use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use oxc_allocator::Allocator;
use oxc_ast::ast::Statement;
use oxc_parser::Parser;
use oxc_span::SourceType;

/// Parses `text` directly with `oxc_parser` and returns top-level `(Kind, slice)` pairs.
#[must_use = "caller inspects the library-walked syntax elements"]
pub(crate) fn walked(text: &str) -> Vec<(Kind, String)> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, text, SourceType::ts()).parse();
    let mut out = vec![(Kind::Node(Node::Program), text.to_owned())];
    for stmt in &parsed.program.body {
        let kind = if matches!(stmt, Statement::FunctionDeclaration(_)) {
            Kind::Node(Node::FunctionDeclaration)
        } else if matches!(stmt, Statement::ClassDeclaration(_)) {
            Kind::Node(Node::ClassDeclaration)
        } else if matches!(stmt, Statement::VariableDeclaration(_)) {
            Kind::Node(Node::VariableDeclaration)
        } else if matches!(stmt, Statement::ImportDeclaration(_)) {
            Kind::Node(Node::ImportDeclaration)
        } else if matches!(stmt, Statement::ExportNamedDeclaration(_)) {
            Kind::Node(Node::ExportNamedDeclaration)
        } else if matches!(stmt, Statement::ExportDefaultDeclaration(_)) {
            Kind::Node(Node::ExportDefaultDeclaration)
        } else {
            Kind::Node(Node::ExpressionStatement)
        };
        out.push((kind, String::new()));
    }
    out
}
