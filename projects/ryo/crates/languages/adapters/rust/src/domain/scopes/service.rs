//! Read Rust scopes and stream their rows in syntax order.

use super::interface::ScopesServicePort;
use super::types::Namelessness;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{ancestors, child, end, kind, start};
use crate::domain::syntax::types::{Kind, kind_bits};
use ryo_language::{Dictionary, FunctionRow, Rows, ScopeRow, Tree};

use super::constants::FILE_OWNER;

/// The nearest function that encloses the element at `at`, itself not counted.
#[must_use = "discarding the returned value drops computed data"]
fn enclosing_function(
    tree: &Tree<'_>,
    at: ryo_language::Position,
) -> Option<ryo_language::Position> {
    ancestors(tree, at).find(|each| kind(tree, *each) == Kind::Node(Node::Fn))
}

/// The scope that directly encloses the scope at `at`: the nearest function, `impl`, trait or module that holds it, or the module of the
/// file, which is the root and encloses itself.
#[must_use = "discarding the returned value drops computed data"]
fn enclosing_scope(tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::Position {
    ancestors(tree, at)
        .find(|each| {
            matches!(
                kind(tree, *each),
                Kind::Node(Node::Fn | Node::Impl | Node::Trait | Node::Module)
            )
        })
        .unwrap_or(FILE_OWNER)
}

/// Whether the element at `at` is a `fn` that writes no name: what the parser makes of a broken one, which declares nothing.
#[must_use = "discarding the returned value drops computed data"]
fn is_nameless_function(tree: &Tree<'_>, at: ryo_language::Position) -> Namelessness {
    if kind(tree, at) == Kind::Node(Node::Fn) && child(tree, at, Kind::Node(Node::Name)).is_none() {
        Namelessness::Nameless
    } else {
        Namelessness::Named
    }
}

/// Resolve scopes and encode their owners with the worker's selected cells.
#[derive(Clone, Debug)]
pub(super) struct ScopesService<I, C> {
    /// Selected worker recorder.
    instruments: I,
    /// Selected owner encoder.
    cells: C,
}
impl<I: ryo_language::Instruments, C> ScopesService<I, C> {
    /// Retain the caller's owner codec.
    pub(super) const fn new(instruments: I, cells: C) -> Self {
        Self { instruments, cells }
    }
}
impl<I: ryo_language::Instruments, C: ryo_language::Cells> ScopesServicePort
    for ScopesService<I, C>
{
    #[cfg(test)]
    fn enclosing_function(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Position> {
        enclosing_function(tree, at)
    }

    fn enclosing_scope(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> ryo_language::Position {
        enclosing_scope(tree, at)
    }

    fn owner(&self, tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopesService.owner)
            )
            .into(),
            || {
                self.cells.node_id(
                    tree.file,
                    enclosing_function(tree, at).unwrap_or(FILE_OWNER),
                )
            },
        )
    }

    fn is_nameless_function(&self, tree: &Tree<'_>, at: ryo_language::Position) -> Namelessness {
        is_nameless_function(tree, at)
    }
}

/// Streams the requested rows using this worker's file view.
#[derive(Clone, Debug)]
pub(crate) struct ScopeWriter<I, V, E, C, T> {
    /// The provider recorder.
    instruments: I,
    /// Walked file traversal and cell conversion.
    view: V,
    /// Read the syntax elements visited by the file view.
    elements: E,
    /// Encode node identifiers.
    cells: C,
    /// Interpret Rust syntax for this family of rows.
    syntax: T,
}

impl<I: ryo_language::Instruments, V, E, C, T> ScopeWriter<I, V, E, C, T> {
    /// Bind the recorder and file view once per worker.
    pub(crate) const fn new(instruments: I, view: V, elements: E, cells: C, syntax: T) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            syntax,
        }
    }
}

impl<
    I: ryo_language::Instruments,
    V: FileViewServicePort,
    E: ryo_language::ElementReads,
    C: ryo_language::Cells,
    T: ScopesServicePort,
> super::interface::WriteScopes for ScopeWriter<I, V, E, C, T>
{
    fn scope_rows(&self, file: FileParts<'_>, rows: &mut impl Rows<ScopeRow>) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopeWriter.scope_rows)
            )));
        let FileParts { tree, .. } = file;
        let wanted = [
            kind_bits(Kind::Node(Node::SourceFile)),
            kind_bits(Kind::Node(Node::Module)),
            kind_bits(Kind::Node(Node::Impl)),
            kind_bits(Kind::Node(Node::Trait)),
            kind_bits(Kind::Node(Node::Fn)),
        ];
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                continue;
            }
            if self.syntax.is_nameless_function(&tree, at) != Namelessness::Named {
                continue;
            }
            let enclosing = self.syntax.enclosing_scope(&tree, at);
            rows.write(ScopeRow {
                parent: self.cells.node_id(tree.file, enclosing),
                child: self.cells.node_id(tree.file, at),
                file: tree.file,
                span: ryo_language::ByteSpan {
                    start: start(&tree, at),
                    end: end(&tree, at),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
    fn function_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
        rows: &mut impl Rows<FunctionRow>,
    ) {
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopeWriter.function_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let tokens = ryo_language::author::concepts::element_reads::service::FirstTokenService::new(
            &self.instruments,
        );
        let fn_kind = kind_bits(Kind::Node(Node::Fn));
        for at in self.view.visited(tree.elements, VisitScope::OwnOnly) {
            if self.elements.kind_at(tree.elements, at) != fn_kind {
                continue;
            }
            let Some(node) = child(&tree, at, Kind::Node(Node::Name)) else {
                continue;
            };
            let ryo_language::FirstToken::Text(name) = tokens.first_token_text(tree.elements, node)
            else {
                continue;
            };
            rows.write(FunctionRow {
                id: self.cells.node_id(tree.file, at),
                name: self.view.cell(name, symbols, tree.source, words),
                file: tree.file,
                span: ryo_language::ByteSpan {
                    start: start(&tree, at),
                    end: end(&tree, at),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }
}
