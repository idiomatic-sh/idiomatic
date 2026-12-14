//! Read one classification row per original expression and union member.
use crate::domain::expression_types::interface::{ExpressionTypes as _, WriteExpressionTypes as _};
use crate::domain::expression_types::service::ExpressionTypesService;
use crate::domain::node::interface::NodeIndexServicePort as _;
use crate::domain::node::interface::NodeServicePort as _;
use crate::domain::node::service::NodeService;
use crate::domain::relations::types::PythonFile;
use crate::domain::type_facts::interface::TypeFacts as _;
use crate::types::IndexedFile;

use crate::domain::model_view::types::PartState;

/// The reason incomplete parser payloads cannot establish basic types.
use super::constants::INCOMPLETE;
/// Reads inferred expression classifications on demand.
pub(super) struct ExpressionTypeItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ExpressionTypeItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Says the relation is read only in part when the parser did not read the whole file: a type may be missing.
fn told_incomplete(
    file: &PythonFile<
        '_,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
        impl crate::domain::node::interface::NodeServicePort,
    >,
    rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
) {
    if file.syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
        rows.partial(
            ryo_language::ReportText::from(INCOMPLETE),
            ryo_language::Missing::Any,
        );
    }
}

/// Finds the basic type of the file's nodes, when no fill of the file has yet: an operation's type is read from its operands',
/// so the types are found whole, once, by the first fill that asks, whole or by key.
fn typed(
    file: &mut PythonFile<
        '_,
        impl ryo_language::Instruments,
        impl crate::domain::model_view::interface::BuildModel,
        impl crate::domain::node::interface::NodeServicePort,
    >,
) {
    if file.analysed.types == PartState::Pending {
        file.types
            .resolutions(&file.syntax, &mut file.buffers.types);
        file.analysed.types = PartState::Ready;
    }
}

// The engine fills `expression-type` from the walked file: every row of the file, or the rows of one expression, read from the
// type the file's types give it.
impl<I: ryo_language::Instruments> ryo_language::FillItem for ExpressionTypeItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::ExpressionType;

    ryo_language::fills! {
        method ExpressionTypeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            told_incomplete(file, rows);
            typed(file);
            ExpressionTypesService.writer(kit).expression_type_rows(&file.syntax, &file.buffers.types, words, &mut file.model.words.get_mut().fixed, rows);
        }
    }
}

impl<I: ryo_language::Instruments> ryo_language::KeyedFillItem for ExpressionTypeItem<I> {
    ryo_language::fills! {
        method ExpressionTypeItem, self, kit = &self.instruments;
        keys(ryo_language::ExpressionType);
        key(ryo_language::Column::ExpressionType(ryo_language::ExpressionTypeColumn::Id)) |file, words, key, rows| {
            told_incomplete(file, rows);
            typed(file);
            let Some(place) = NodeService.keyed_place(file.syntax.file, file.syntax.tree, key) else {
                return;
            };
            if let Some(found) = file.buffers.types.get(usize::from(NodeService.index_of(place))) {
                let id = NodeService.table_id(file.syntax.tree.segments, place);
                ExpressionTypesService.type_rows(&file.syntax, words, &mut file.model.words.get_mut().fixed, id, found, rows);
            }
        }
    }
}
