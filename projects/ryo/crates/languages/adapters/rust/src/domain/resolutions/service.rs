//! Resolve unqualified type names in the current file.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::FileParts;
use crate::domain::file_view::types::VisitScope;
use crate::domain::nodes::types::Node;
use crate::domain::references::interface::ReferencesServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::NodeId;
use ryo_language::author::concepts::symbol_table::types::SymbolText;

use super::interface::ResolutionsServicePort;
use super::types::LexicalBinding;
use super::types::PlainTypeName;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::declarations::types::FoundDeclaration;
use crate::domain::file_view::types::RustTree;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::navigation::types::FoundPosition;
use crate::domain::rust_columns::interface::RustColumnsServicePort as Columns;
use crate::domain::spelling::types::RustSpelling;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::ResolvesRow;
/// Rust resolutions and their worker-bound policies.
#[derive(Clone)]
pub(super) struct ResolutionsService<I, V, E, C, P, D, A> {
    /// Worker recorder.
    instruments: I,
    /// Visited file and symbol access.
    view: V,
    /// Typed syntax element reader.
    elements: E,
    /// Catalog cell encoder.
    cells: C,
    /// Resolve name references.
    references: P,
    /// Rust declaration semantics.
    declarations: D,
    /// Syntax navigation selected by the worker.
    navigation: A,
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: Columns,
    C: Cells,
    P: ReferencesServicePort,
    D: DeclarationsServicePort,
    A: NavigationServicePort,
> ResolutionsService<I, V, E, C, P, D, A>
{
    /// Bind the worker's reader dependencies once.
    pub(super) const fn new(
        instruments: I,
        view: V,
        elements: E,
        cells: C,
        references: P,
        declarations: D,
        navigation: A,
    ) -> Self {
        Self {
            instruments,
            view,
            elements,
            cells,
            references,
            declarations,
            navigation,
        }
    }
}
impl<
    I: Instruments,
    V: FileViewServicePort,
    E: Columns,
    C: Cells,
    P: ReferencesServicePort,
    D: DeclarationsServicePort,
    A: NavigationServicePort,
> ResolutionsServicePort for ResolutionsService<I, V, E, C, P, D, A>
{
    fn holder(&self, tree: &RustTree<'_>, at: Position) -> NodeId {
        self.cells.node_id(
            tree.file,
            self.navigation
                .ancestors(tree, at)
                .find(|each| {
                    matches!(
                        self.navigation.kind(tree, *each),
                        Kind::Node(
                            Node::Struct
                                | Node::Enum
                                | Node::Union
                                | Node::TypeAlias
                                | Node::Fn
                                | Node::Trait
                                | Node::Impl
                                | Node::Const
                                | Node::Static
                        )
                    )
                })
                .unwrap_or(Position::from(0)),
        )
    }
    fn resolves_rows(
        &self,
        file: FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = ResolvesRow> {
        let scope = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ResolutionsService.resolves_rows)
        )));
        let FileParts { tree, symbols, .. } = file;
        let path_type_kind = syntax_types::kind_bits(Kind::Node(Node::PathType));
        self.view
            .visited(tree.elements, VisitScope::OwnOnly)
            .filter_map(move |at| {
                let _span = &scope;
                if self.elements.kind_at(tree.elements, at) != path_type_kind {
                    return None;
                }
                let PlainTypeName::Plain(name) = self.plain_type_name(&tree, at) else {
                    return None;
                };
                let LexicalBinding::Bound(definition) = self.binding_of(&tree, at, name) else {
                    return None;
                };
                let owner = self.holder(&tree, at);
                Some(ResolvesRow {
                    occurrence: self.cells.node_id(tree.file, at),
                    owner,
                    name: self.view.cell(name, symbols, tree.source, words),
                    definition: self.cells.node_id(tree.file, definition),
                    file: tree.file,
                    span: ByteSpan {
                        start: self.navigation.start(&tree, at),
                        end: self.navigation.end(&tree, at),
                    },
                })
            })
    }
    fn plain_type_name(&self, tree: &RustTree<'_>, at: Position) -> PlainTypeName {
        let FoundPosition::Found(path) = self.navigation.child(tree, at, Kind::Node(Node::Path))
        else {
            return PlainTypeName::Absent;
        };
        let mut parts = self.references.segments(tree, path);
        let Some(name) = parts.next() else {
            return PlainTypeName::Absent;
        };
        if parts.next().is_none() {
            PlainTypeName::Plain(name)
        } else {
            PlainTypeName::Absent
        }
    }
    fn binding_of(&self, tree: &RustTree<'_>, at: Position, name: RustSpelling) -> LexicalBinding {
        let RustSpelling::Source(wanted) = name else {
            return LexicalBinding::Unresolved;
        };
        let SymbolText::Text(expected) = SymbolText::from((tree.source, wanted.start, wanted.end))
        else {
            return LexicalBinding::Unresolved;
        };
        let matches_name = |other: RustSpelling| matches!(other,RustSpelling::Source(span) if SymbolText::from((tree.source,span.start,span.end))==SymbolText::Text(expected));
        LexicalBinding::from(self.navigation.ancestors(tree, at).find_map(|scope| {
            let named = |item: Position| {
                Option::from(self.navigation.child(tree, item, Kind::Node(Node::Name)))
                    .and_then(|each| Option::from(self.navigation.name_text(tree, each)))
                    .is_some_and(matches_name)
            };
            match self.navigation.kind(tree, scope) {
                Kind::Node(Node::SourceFile | Node::ItemList | Node::StmtList) => self
                    .elements
                    .children(tree.elements, scope)
                    .find_map(|item| match self.navigation.kind(tree, item) {
                        Kind::Node(
                            Node::Struct | Node::Enum | Node::Union | Node::TypeAlias | Node::Trait,
                        ) => named(item).then_some(item),
                        Kind::Node(Node::Use) => (u32::from(item) + 1
                            ..=u32::from(self.navigation.last_descendant(tree, item)))
                            .map(Position::from)
                            .find(|each| {
                                self.navigation.kind(tree, *each) == Kind::Node(Node::UseTree)
                                    && matches!(
                                        self.declarations.imported(tree, *each),
                                        FoundDeclaration::Declared(bound) if matches_name(bound.name)
                                    )
                            }),
                        Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
                    }),
                Kind::Node(
                    Node::Fn
                    | Node::Struct
                    | Node::Enum
                    | Node::Union
                    | Node::Trait
                    | Node::TypeAlias
                    | Node::Impl,
                ) => {
                    let list = Option::from(self.navigation.child(
                        tree,
                        scope,
                        Kind::Node(Node::GenericParamList),
                    ))?;
                    self.elements.children(tree.elements, list).find(|each| {
                        self.navigation.kind(tree, *each) == Kind::Node(Node::TypeParam)
                            && named(*each)
                    })
                }
                Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
            }
        }))
    }
}
