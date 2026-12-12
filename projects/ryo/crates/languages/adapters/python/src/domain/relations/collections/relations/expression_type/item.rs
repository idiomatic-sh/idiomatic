//! Read one classification row per original expression and union member.
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_view::types::PythonWalk;
use crate::domain::node::interface::Node as _;
use crate::domain::node::service::NodeService;
use crate::domain::relations::types::PythonFile;
use crate::domain::type_facts::interface::TypeFacts as _;
use crate::domain::type_facts::service::TypeFactsService;

use crate::domain::model_names::types::FixedWords;
use crate::domain::model_view::types::PartState;

use crate::domain::node::types::SyntaxFile;
use crate::domain::syntax::service::{category_of, kind_of};

use crate::domain::{expression_types::types::Resolution, nodes::types::Category};
use ryo_language::TreeRead as _;

/// The reason incomplete parser payloads cannot establish basic types.
use super::constants::INCOMPLETE;
/// Reads inferred expression classifications on demand.
pub(crate) struct ExpressionTypeItem<I>(core::marker::PhantomData<I>);

/// Says the relation is read only in part when the parser did not read the whole file: a type may be missing.
fn told_incomplete(
    file: &PythonFile<'_, impl ryo_language::Instruments>,
    rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
) {
    if file.syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
        rows.partial(
            ryo_language::ReportText::from(INCOMPLETE),
            ryo_language::Missing::Any,
        );
    }
}

/// Writes the rows of the node `id`, whose basic type is `found`: one for each type it may be; none for a node that is no
/// expression.
fn type_rows(
    file: &SyntaxFile<'_>,
    words: &mut ryo_language::Dictionary,
    memo: &mut FixedWords,
    id: ryo_language::Position,
    found: &Resolution,
    rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
) {
    if category_of(kind_of((file.table).kind_of(id))) != Category::Expression {
        return;
    }
    let mut write = |resolution: ryo_language::NameText<'static>,
                     kind: ryo_language::NameText<'static>| {
        rows.write(ryo_language::ExpressionTypeRow {
            id: NodeService.node_cell(file, id),
            resolution: ModelNamesService.fixed_word(words, memo, resolution),
            type_: ModelNamesService.fixed_word(words, memo, kind),
            file: file.file,
            span: NodeService.span_at(file, id),
        });
    };
    let name = crate::domain::expression_types::constants::name;
    let (label, none) = (
        ryo_language::NameText::from,
        ryo_language::NameText::from(super::constants::NO_TYPE),
    );
    match found {
        Resolution::Atom(kind) => write(label(super::constants::ATOM), name(*kind)),
        Resolution::Union(kinds) => {
            for kind in kinds {
                write(label(super::constants::UNION), name(*kind));
            }
        }
        Resolution::Unknown => write(label(super::constants::UNKNOWN), none),
        Resolution::TypeError => write(label(super::constants::TYPE_ERROR), none),
    }
}

/// Finds the basic type of the file's nodes, when no fill of the file has yet: an operation's type is read from its operands',
/// so the types are found whole, once, by the first fill that asks, whole or by key.
fn typed(file: &mut PythonFile<'_, impl ryo_language::Instruments>) {
    if file.analysed.types == PartState::Pending {
        TypeFactsService.resolutions(&file.syntax, &mut file.buffers.types);
        file.analysed.types = PartState::Ready;
    }
}

// The engine fills `expression-type` from the walked file: every row of the file, or the rows of one expression, read from the
// type the file's types give it.
ryo_language::fills! {
    ExpressionTypeItem<I> => ryo_language::ExpressionType, walk(PythonWalk<I>) |file, words, rows| {
        told_incomplete(file, rows);
        typed(file);
        let memo = &mut file.model.words.get_mut().fixed;
        for (place, found) in file.buffers.types.iter().enumerate() {
            let place = ryo_language::Position::from(u32::try_from(place).unwrap_or(u32::MAX));
            let id = NodeService.table_id(file.syntax.tree.segments, place);
            type_rows(&file.syntax, words, memo, id, found, rows);
        }
    }
    key(ryo_language::Column::ExpressionType(ryo_language::ExpressionTypeColumn::Id)) |file, words, key, rows| {
        told_incomplete(file, rows);
        typed(file);
        let Some(place) = NodeService.keyed_place(file.syntax.file, file.syntax.tree, key) else {
            return;
        };
        if let Some(found) = file.buffers.types.get(usize::from(NodeService.index_of(place))) {
            let id = NodeService.table_id(file.syntax.tree.segments, place);
            type_rows(&file.syntax, words, &mut file.model.words.get_mut().fixed, id, found, rows);
        }
    }
}
