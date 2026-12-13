//! Read Rust scopes and stream their rows in syntax order.

use super::interface::Scopes;
use super::types::Namelessness;
use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{ancestors, child, end, kind, kind_bits, start};
use crate::domain::syntax::types::Kind;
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

/// Read scopes with the selected syntax services.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScopesService<C> {
    /// Node identities.
    cells: C,
}
impl<C: ryo_language::Cells> ScopesService<C> {
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(cells: C) -> Self {
        Self { cells }
    }
}
impl<C: ryo_language::Cells> Scopes for ScopesService<C> {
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
        self.cells.node_id(
            tree.file,
            enclosing_function(tree, at).unwrap_or(FILE_OWNER),
        )
    }

    fn is_nameless_function(&self, tree: &Tree<'_>, at: ryo_language::Position) -> Namelessness {
        is_nameless_function(tree, at)
    }
}

/// Stream scopes from the selected file reader.
pub(crate) struct ScopeWriter<V, I, S, C, T> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
    /// Lexical ownership.
    scopes: S,
    /// Node identities.
    cells: C,
    /// Measured first-token lookup.
    tokens: T,
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    S: Scopes,
    C: ryo_language::Cells,
    T: ryo_language::FirstTokens,
> ScopeWriter<V, I, S, C, T>
{
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(reader: V, instruments: I, scopes: S, cells: C, tokens: T) -> Self {
        Self {
            reader,
            instruments,
            scopes,
            cells,
            tokens,
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    S: Scopes,
    C: ryo_language::Cells,
    T: ryo_language::FirstTokens,
> crate::domain::file_view::interface::WriteScopes for ScopeWriter<V, I, S, C, T>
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
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&self.reader.element_kind(tree.elements, at)) {
                continue;
            }
            if self.scopes.is_nameless_function(&tree, at) != Namelessness::Named {
                continue;
            }
            let enclosing = self.scopes.enclosing_scope(&tree, at);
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
        words: &mut Dictionary<impl ryo_language::Instruments>,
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
        let fn_kind = kind_bits(Kind::Node(Node::Fn));
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if self.reader.element_kind(tree.elements, at) != fn_kind {
                continue;
            }
            let Some(node) = child(&tree, at, Kind::Node(Node::Name)) else {
                continue;
            };
            let ryo_language::FirstToken::Text(name) =
                self.tokens.first_token_text(tree.elements, node)
            else {
                continue;
            };
            rows.write(FunctionRow {
                id: self.cells.node_id(tree.file, at),
                name: self.reader.cell(name, symbols, tree.source, words),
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
