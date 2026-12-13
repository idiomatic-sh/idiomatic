//! Resolve unqualified type names in the current file.

use crate::domain::file_view::interface::ReadFile;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::rust_syntax::interface::RustSyntax as _;
use ryo_language::{ByteSpan, ResolvesRow};

use crate::domain::syntax::types::Kind;
use ryo_language::Tree;

/// Write the resolves relation using the reader and recorder chosen for this walk.
pub(crate) struct ResolutionsService<V, I, R, D> {
    /// File traversal and cell conversion.
    reader: V,
    /// Worker measuring kit.
    instruments: I,
    /// Path and call reader.
    references: R,
    /// Declaration reader.
    declarations: D,
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    R: crate::domain::references::interface::ReadReferences,
    D: crate::domain::declarations::interface::ReadDeclarations,
> ResolutionsService<V, I, R, D>
{
    /// Bind the readers selected for this worker.
    #[must_use = "keep the selected worker"]
    pub(crate) const fn new(reader: V, instruments: I, references: R, declarations: D) -> Self {
        Self {
            reader,
            instruments,
            references,
            declarations,
        }
    }
    /// What the scope `scope` binds `name` to, when it does: a type the scope declares, a name a `use` of it brings in, or a type
    /// parameter of the item it is.
    fn binds(
        &self,
        tree: &Tree<'_>,
        scope: ryo_language::Position,
        name: ryo_language::Symbol,
    ) -> Option<ryo_language::Position> {
        let syntax = self.reader.syntax();
        let named = |item: ryo_language::Position| {
            syntax
                .child(tree, item, Kind::Node(Node::Name))
                .and_then(|each| syntax.name_text(tree, each))
                == Some(name)
        };
        match syntax.kind(tree, scope) {
            Kind::Node(Node::SourceFile | Node::ItemList | Node::StmtList) => self
                .reader
                .child_positions(tree.elements, scope)
                .find_map(|item| match syntax.kind(tree, item) {
                    Kind::Node(
                        Node::Struct | Node::Enum | Node::Union | Node::TypeAlias | Node::Trait,
                    ) => named(item).then_some(item),
                    Kind::Node(Node::Use) => (u32::from(item) + 1
                        ..=u32::from(syntax.last_descendant(tree, item)))
                        .map(ryo_language::Position::from)
                        .find(|each| {
                            syntax.kind(tree, *each) == Kind::Node(Node::UseTree)
                                && self
                                    .declarations
                                    .imported(tree, *each)
                                    .is_some_and(|bound| bound.name == name)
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
                let list = syntax.child(tree, scope, Kind::Node(Node::GenericParamList))?;
                self.reader
                    .child_positions(tree.elements, list)
                    .find(|each| {
                        syntax.kind(tree, *each) == Kind::Node(Node::TypeParam) && named(*each)
                    })
            }
            Kind::Node(_) | Kind::Token(_) | Kind::Extra(_) => None,
        }
    }
}
impl<
    V: ReadFile,
    I: ryo_language::Instruments,
    R: crate::domain::references::interface::ReadReferences,
    D: crate::domain::declarations::interface::ReadDeclarations,
> super::interface::Resolutions for ResolutionsService<V, I, R, D>
{
    fn resolves_rows(
        &self,
        file: FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ResolvesRow>,
    ) {
        let syntax = self.reader.syntax();
        let start_point = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ResolutionsService.resolves_rows)
            )));
        let FileParts { tree, symbols, .. } = file;
        let path_type_kind = syntax.kind_bits(Kind::Node(Node::PathType));
        for at in self.reader.visited(tree.elements, VisitScope::OwnOnly) {
            if self.reader.element_kind(tree.elements, at) != path_type_kind {
                continue;
            }
            let Some(name) = self.plain_type_name(&tree, at) else {
                continue;
            };
            let Some(definition) = self.binding_of(&tree, at, name) else {
                continue;
            };
            let owner = self.holder(&tree, at);
            rows.write(ResolvesRow {
                occurrence: syntax.node_id(&tree, at),
                owner: self.reader.cell(owner, symbols, tree.source, words),
                name: self.reader.cell(name, symbols, tree.source, words),
                definition: syntax.node_id(&tree, definition),
                file: tree.file,
                span: ByteSpan {
                    start: syntax.start(&tree, at),
                    end: syntax.end(&tree, at),
                },
            });
        }
        self.instruments.leave(start_point, &[]);
    }

    fn plain_type_name(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Symbol> {
        let path = self
            .reader
            .syntax()
            .child(tree, at, Kind::Node(Node::Path))?;
        let (mut counted, mut only) = (0_i32, ryo_language::NO_SYMBOL);
        self.references.segments(tree, path, &mut |segment| {
            counted += 1_i32;
            only = segment;
        });
        (counted == 1).then_some(only)
    }

    fn binding_of(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
        name: ryo_language::Symbol,
    ) -> Option<ryo_language::Position> {
        self.reader
            .syntax()
            .ancestors(tree, at)
            .find_map(|scope| self.binds(tree, scope, name))
    }

    fn holder(&self, tree: &Tree<'_>, at: ryo_language::Position) -> ryo_language::NodeId {
        let syntax = self.reader.syntax();
        syntax.node_id(
            tree,
            syntax
                .ancestors(tree, at)
                .find(|each| {
                    matches!(
                        syntax.kind(tree, *each),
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
                .unwrap_or(ryo_language::Position::from(0)),
        )
    }
}
