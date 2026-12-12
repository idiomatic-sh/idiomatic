//! The `defines` relation of the language: every name a file declares or brings in, its refinement under its shared kind.

use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::bindings::types::PossibleConstant;
use crate::domain::declarations::interface::Declarations as _;
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::relations::constants::{NAME_LIKE_CONSTANT, VARIABLE};
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::service::kind_bits;
use crate::domain::syntax::types::Kind;
use ryo_language::{
    Cells as _, CellsService, Defines, DefinesRow, Dictionary, ElementReads as _,
    ElementReadsService, Missing, ReportText, Rows,
};

/// The reader implementing the `defines` relation's rows.
pub(crate) struct DefinesItem;

impl RustFill for DefinesItem {
    type Relation = Defines;

    ryo_language::fills! {
        method DefinesItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<DefinesRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let wanted = [
                kind_bits(Kind::Node(Node::Struct)),
                kind_bits(Kind::Node(Node::Enum)),
                kind_bits(Kind::Node(Node::Variant)),
                kind_bits(Kind::Node(Node::RecordField)),
                kind_bits(Kind::Node(Node::Trait)),
                kind_bits(Kind::Node(Node::Const)),
                kind_bits(Kind::Node(Node::Static)),
                kind_bits(Kind::Node(Node::Module)),
                kind_bits(Kind::Node(Node::TypeAlias)),
                kind_bits(Kind::Node(Node::Union)),
                kind_bits(Kind::Node(Node::MacroRules)),
                kind_bits(Kind::Node(Node::MacroDef)),
                kind_bits(Kind::Node(Node::TypeParam)),
                kind_bits(Kind::Node(Node::ConstParam)),
                kind_bits(Kind::Node(Node::LetStmt)),
                kind_bits(Kind::Node(Node::IdentPat)),
                kind_bits(Kind::Node(Node::Fn)),
                kind_bits(Kind::Node(Node::TupleField)),
                kind_bits(Kind::Node(Node::LifetimeParam)),
                kind_bits(Kind::Node(Node::UseTree)),
                kind_bits(Kind::Node(Node::ExternCrate)),
                kind_bits(Kind::Node(Node::Impl)),
                kind_bits(Kind::Node(Node::Label)),
            ];
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if !wanted.contains(&ElementReadsService.kind_at(tree.elements, at)) {
                    continue;
                }
                match DeclarationsService.declaration(&tree, symbols, at) {
                    Some(declared) => {
                        let refinement = DeclarationsService.refined(&tree, symbols, &declared);
                        let owner = ScopesService.owner(&tree, at);
                        rows.write(DefinesRow {
                            id: CellsService
                                .node_id(tree.file, DeclarationsService.identity(&declared, at)),
                            kind: DeclarationsService.declaration_kind(declared.declared),
                            refinement: FileViewService.cell(refinement, symbols, tree.source, words),
                            name: FileViewService.cell(declared.name, symbols, tree.source, words),
                            owner: FileViewService.cell(owner, symbols, tree.source, words),
                            file: tree.file,
                            span: DeclarationsService.declaration_span(&declared),
                        });
                    }
                    None => {
                        if BindingsService.names_a_possible_constant(&tree, at)
                            == PossibleConstant::Possible
                        {
                            rows.partial(
                                ReportText::from(NAME_LIKE_CONSTANT),
                                Missing::Kind(VARIABLE),
                            );
                        }
                    }
                }
            }
        }
    }
}
