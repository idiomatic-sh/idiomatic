//! Read one classification row per original expression and union member.
use crate::domain::relations::types::PythonFile;
use crate::domain::type_facts::interface::TypeFactsServicePort;
use crate::types::IndexedFile;

use crate::domain::model_view::types::PartState;

/// The reason incomplete parser payloads cannot establish basic types.
use super::constants::INCOMPLETE;
/// Reads inferred expression classifications on demand.
pub(super) struct ExpressionTypeItem<I, W, T> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-selected writer.
    writer: W,
    /// Classifies all expressions on the first keyed or whole request.
    types: T,
}

impl<I, W, T> ExpressionTypeItem<I, W, T> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W, types: T) -> Self {
        Self {
            instruments,
            writer,
            types,
        }
    }
}

/// Says the relation is read only in part when the parser did not read the whole file: a type may be missing.
fn told_incomplete(
    file: &PythonFile<'_, impl crate::domain::model_view::interface::BuildModel>,
    rows: &mut impl ryo_language::Rows<ryo_language::ExpressionTypeRow>,
) {
    if file.syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
        rows.partial(
            ryo_language::ReportText::from(INCOMPLETE),
            ryo_language::Missing::Any,
        );
    }
}

impl<I, W, T: TypeFactsServicePort> ExpressionTypeItem<I, W, T> {
    /// Finds the basic type of the file's nodes, when no fill of the file has yet: an operation's type is read from its operands',
    /// so the types are found whole, once, by the first fill that asks, whole or by key.
    fn typed(
        &self,
        file: &mut PythonFile<'_, impl crate::domain::model_view::interface::BuildModel>,
    ) {
        if file.analysed.types == PartState::Pending {
            self.types
                .resolutions(&file.syntax, &mut file.buffers.types);
            file.analysed.types = PartState::Ready;
        }
    }
}
// The engine fills `expression-type` from the walked file: every row of the file, or the rows of one expression, read from the
// type the file's types give it.
impl<
    T: TypeFactsServicePort,
    I: ryo_language::Instruments,
    W: crate::domain::expression_types::interface::ExpressionTypesServicePort,
> ryo_language::FillItem for ExpressionTypeItem<I, W, T>
{
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::ExpressionType;

    ryo_language::fills! {
        method ExpressionTypeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            told_incomplete(file, rows);
            self.typed(file);
            self.writer.expression_type_rows(&file.syntax, &file.buffers.types, words, &mut file.model.words.get_mut().fixed, rows);
        }
    }
}

impl<
    T: TypeFactsServicePort,
    I: ryo_language::Instruments,
    W: crate::domain::expression_types::interface::ExpressionTypesServicePort,
> ryo_language::KeyedFillItem for ExpressionTypeItem<I, W, T>
{
    ryo_language::fills! {
        method ExpressionTypeItem, self, kit = &self.instruments;
        keys(ryo_language::ExpressionType);
        key(ryo_language::Column::ExpressionType(ryo_language::ExpressionTypeColumn::Id)) |file, words, key, rows| {
            told_incomplete(file, rows);
            self.typed(file);
            self.writer.keyed_types(&file.syntax,key,&file.buffers.types,words,&mut file.model.words.get_mut().fixed,rows);
        }
    }
}
