//! Read Rust scopes and stream their rows in syntax order.
use super::constants::FILE_OWNER;
use super::interface::ScopesServicePort;
use super::types::EnclosingFunction;
use super::types::Namelessness;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::VisitScope;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::navigation::types::FoundPosition;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Dictionary;
use ryo_language::FunctionRow;
use ryo_language::Instruments;
use ryo_language::NodeId;
use ryo_language::PointName;
use ryo_language::Position;

use ryo_language::ScopeRow;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::FirstToken;
use ryo_language::author::concepts::element_reads::types::Tree;
/// Rust scopes and their worker-bound policies.
#[derive(Clone)]
pub(super) struct ScopesService<I, V, E, C, A> {
    /// Worker recorder.
    instruments: I,
    /// Visited file and symbol access.
    view: V,
    /// Typed syntax element reader.
    elements: E,
    /// Catalog cell encoder.
    cells: C,
    /// Syntax navigation selected by the worker.
    navigation: A,
}
impl<I: Instruments, V: FileViewServicePort, E: ElementReads, C: Cells, A: NavigationServicePort>
    ScopesService<I, V, E, C, A>
{
    /// Bind the worker's reader dependencies once.
    pub(super) const fn new(instruments: I, view: V, elements: E, cells: C, navigation: A) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            navigation,
        }
    }
}
impl<I: Instruments, V: FileViewServicePort, E: ElementReads, C: Cells, A: NavigationServicePort>
    ScopesServicePort for ScopesService<I, V, E, C, A>
{
    fn enclosing_function(&self, tree: &Tree<'_>, at: Position) -> EnclosingFunction {
        EnclosingFunction::from(
            self.navigation
                .ancestors(tree, at)
                .find(|each| self.navigation.kind(tree, *each) == Kind::Node(Node::Fn)),
        )
    }
    fn enclosing_scope(&self, tree: &Tree<'_>, at: Position) -> Position {
        self.navigation
            .ancestors(tree, at)
            .find(|each| {
                matches!(
                    self.navigation.kind(tree, *each),
                    Kind::Node(Node::Fn | Node::Impl | Node::Trait | Node::Module)
                )
            })
            .unwrap_or(FILE_OWNER)
    }
    fn is_nameless_function(&self, tree: &Tree<'_>, at: Position) -> Namelessness {
        if self.navigation.kind(tree, at) == Kind::Node(Node::Fn)
            && self.navigation.child(tree, at, Kind::Node(Node::Name)) == FoundPosition::Absent
        {
            Namelessness::Nameless
        } else {
            Namelessness::Named
        }
    }
    fn owner(&self, tree: &Tree<'_>, at: Position) -> NodeId {
        self.instruments.measure_leaf(
            concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopesService.owner)
            )
            .into(),
            || {
                let owner = match self.enclosing_function(tree, at) {
                    EnclosingFunction::Enclosed(function) => function,
                    EnclosingFunction::TopLevel => FILE_OWNER,
                };
                self.cells.node_id(tree.file, owner)
            },
        )
    }
    fn scope_rows(&self, file: &mut FileParts<'_>) -> impl Iterator<Item = ScopeRow> {
        let span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ScopeWriter.scope_rows)
        )));
        let tree = &file.tree;
        let wanted = [
            syntax_types::kind_bits(Kind::Node(Node::SourceFile)),
            syntax_types::kind_bits(Kind::Node(Node::Module)),
            syntax_types::kind_bits(Kind::Node(Node::Impl)),
            syntax_types::kind_bits(Kind::Node(Node::Trait)),
            syntax_types::kind_bits(Kind::Node(Node::Fn)),
        ];
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &span;
                if !wanted.contains(&self.elements.kind_at(tree.elements, at)) {
                    return None;
                }
                if self.is_nameless_function(tree, at) != Namelessness::Named {
                    return None;
                }
                let enclosing = self.enclosing_scope(tree, at);
                Some(ScopeRow {
                    parent: self.cells.node_id(tree.file, enclosing),
                    child: self.cells.node_id(tree.file, at),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(tree, at),
                        end: self.navigation.end(tree, at),
                    },
                })
            })
    }
    fn function_rows(
        &self,
        file: &mut FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = FunctionRow> {
        let span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ScopeWriter.function_rows)
        )));
        let tree = &file.tree;
        let symbols = &mut *file.symbols;

        let fn_kind = syntax_types::kind_bits(Kind::Node(Node::Fn));
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &span;
                if self.elements.kind_at(tree.elements, at) != fn_kind {
                    return None;
                }
                let FoundPosition::Found(node) =
                    self.navigation.child(tree, at, Kind::Node(Node::Name))
                else {
                    return None;
                };
                let FirstToken::Text(name) = self.elements.first_token_text(tree.elements, node)
                else {
                    return None;
                };
                Some(FunctionRow {
                    id: self.cells.node_id(tree.file, at),
                    name: self.view.cell(name, symbols, tree.source, words),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(tree, at),
                        end: self.navigation.end(tree, at),
                    },
                })
            })
    }
}
