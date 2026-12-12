//! The `parameter` relation of the language: a parameter of a function, a method or a closure.

use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::bindings::types::BindingSpread;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::interface::RustFill;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::nodes::types::Node;
use crate::domain::refinements::interface::Refinements as _;
use crate::domain::refinements::service::RefinementsService;
use crate::domain::relations::constants::SELF_VALUE;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::scopes::types::Namelessness;
use crate::domain::syntax::service::{child, end, interned, kind, kind_bits, start};
use crate::domain::syntax::types::Kind;
use ryo_language::{
    ByteSpan, Cells as _, CellsService, Dictionary, ElementReads as _, ElementReadsService,
    Integer, NameText, Parameter, ParameterKind, ParameterRow, Rows,
};

/// The reader implementing the `parameter` relation's rows.
pub(crate) struct ParameterItem;

impl RustFill for ParameterItem {
    type Relation = Parameter;

    ryo_language::fills! {
        method ParameterItem;
        fn fill(file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>, words: &mut Dictionary, rows: &mut impl Rows<ParameterRow>) {
            let FileParts { tree, symbols, .. } = FileViewService.split(file);
            let wanted = [
                kind_bits(Kind::Node(Node::Fn)),
                kind_bits(Kind::Node(Node::ClosureExpr)),
            ];
            for at in FileViewService.visited(tree.elements, VisitScope::OwnOnly) {
                if !wanted.contains(&ElementReadsService.kind_at(tree.elements, at)) {
                    continue;
                }
                if ScopesService.is_nameless_function(&tree, at) != Namelessness::Named {
                    continue;
                }
                let Some(list) = child(&tree, at, Kind::Node(Node::ParamList)) else {
                    continue;
                };
                for (index, parameter) in BindingsService.parameters_of(&tree, list).enumerate() {
                    let ordinal = Integer::from(i64::from(u32::try_from(index).unwrap_or(u32::MAX)));
                    if kind(&tree, parameter) == Kind::Node(Node::SelfParam) {
                        let refinement = interned(&tree, symbols, RefinementsService.receiver_name());
                        let name = interned(&tree, symbols, NameText::from(SELF_VALUE));
                        rows.write(ParameterRow {
                            id: CellsService.node_id(tree.file, parameter),
                            kind: ParameterKind::Receiver,
                            refinement: FileViewService.cell(refinement, symbols, tree.source, words),
                            name: FileViewService.cell(name, symbols, tree.source, words),
                            ordinal,
                            owner: CellsService.node_id(tree.file, at),
                            file: tree.file,
                            span: ByteSpan {
                                start: start(&tree, parameter),
                                end: end(&tree, parameter),
                            },
                        });
                    } else {
                        let bound = BindingsService.binding_of(&tree, parameter);
                        let (param_kind, refinement_name) =
                            match BindingsService.spread(&tree, parameter) {
                                BindingSpread::Rest => (
                                    ParameterKind::VariadicPositional,
                                    RefinementsService.variadic_name(),
                                ),
                                BindingSpread::One => (
                                    ParameterKind::Positional,
                                    RefinementsService.positional_name(),
                                ),
                            };
                        let refinement = interned(&tree, symbols, refinement_name);
                        rows.write(ParameterRow {
                            id: CellsService.node_id(tree.file, bound.id),
                            kind: param_kind,
                            refinement: FileViewService.cell(refinement, symbols, tree.source, words),
                            name: FileViewService.cell(bound.name, symbols, tree.source, words),
                            ordinal,
                            owner: CellsService.node_id(tree.file, at),
                            file: tree.file,
                            span: ByteSpan {
                                start: start(&tree, parameter),
                                end: end(&tree, parameter),
                            },
                        });
                    }
                }
            }
        }
    }
}
