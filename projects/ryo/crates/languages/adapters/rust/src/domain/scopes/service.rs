//! Read Rust scopes and stream their rows in syntax order.

use super::interface::Scopes;
use super::types::Namelessness;
use super::types::ScopeWriter;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{ancestors, child, end, kind, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{Cells as _, Dictionary, ElementReads as _, FunctionRow, Rows, ScopeRow, Tree};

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

/// The owner of the element at `at`: the function that encloses it, or the file.
#[must_use = "discarding the returned value drops computed data"]
fn owner(tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId {
    ryo_language::Cells::node_id(
        &ryo_language::CellsService,
        tree.file,
        enclosing_function(tree, at).unwrap_or(FILE_OWNER),
    )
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

/// Stateless service implementing `Scopes`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ScopesService;

impl Scopes for ScopesService {
    type Writer<'i, I: ryo_language::Instruments + 'i> = ScopeWriter<'i, I>;

    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments,
    {
        ScopeWriter { instruments }
    }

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
        owner(tree, at)
    }

    fn is_nameless_function(&self, tree: &Tree<'_>, at: ryo_language::Position) -> Namelessness {
        is_nameless_function(tree, at)
    }
}

impl<I: ryo_language::Instruments> super::interface::WriteScopes for ScopeWriter<'_, I> {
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
        for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
            if !wanted.contains(&ryo_language::ElementReadsService.kind_at(tree.elements, at)) {
                continue;
            }
            if ScopesService.is_nameless_function(&tree, at) != Namelessness::Named {
                continue;
            }
            let enclosing = ScopesService.enclosing_scope(&tree, at);
            rows.write(ScopeRow {
                parent: ryo_language::CellsService.node_id(tree.file, enclosing),
                child: ryo_language::CellsService.node_id(tree.file, at),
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
        let tokens = ryo_language::author::concepts::element_reads::service::FirstTokenService::new(
            self.instruments,
        );
        let fn_kind = kind_bits(Kind::Node(Node::Fn));
        for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
            if ryo_language::ElementReadsService.kind_at(tree.elements, at) != fn_kind {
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
                id: ryo_language::CellsService.node_id(tree.file, at),
                name: FileViewService.cell(name, symbols, tree.source, words),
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
