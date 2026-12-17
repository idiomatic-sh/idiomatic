//! Read one classification row per original expression and union member.
/// The reason incomplete parser payloads cannot establish basic types.
use super::constants::INCOMPLETE;
use crate::domain::expression_types::interface::{
    ExpressionTypesProjectionServicePort as _, ExpressionTypesServicePort,
};

use crate::domain::model_view::types::PartState;

use crate::domain::model_view::types::PythonFile;
use crate::domain::type_facts::interface::TypeFactsServicePort;
use ryo_language::ExpressionType;
use ryo_language::Missing;
use ryo_language::ReportText;
use ryo_language::author::types::SyntaxCompleteness;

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

impl<I, W, T: TypeFactsServicePort> ExpressionTypeItem<I, W, T> {
    /// Finds the basic type of the file's nodes, when no fill of the file has yet: an operation's type is read from its operands',
    /// so the types are found whole, once, by the first fill that asks, whole or by key.
    fn typed(&self, file: &mut PythonFile<'_>) {
        if file.analysed.types == PartState::Pending {
            self.types
                .resolutions(&file.syntax, &mut file.buffers.types);
            file.analysed.types = PartState::Ready;
        }
    }
}
// The engine fills `expression-type` from the walked file: every row of the file, or the rows of one expression, read from the
// type the file's types give it.
ryo_language::fills! {
    ExpressionTypeItem<I, W: ExpressionTypesServicePort, T: TypeFactsServicePort> => ExpressionType, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            if file.syntax.completeness.syntax == SyntaxCompleteness::Incomplete {
                rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
            }
            owner.typed(file);
            W::Projection::from((&owner.writer,&mut *rows)).expression_type_rows(&file.syntax, &file.buffers.types, words, &mut file.model.words.get_mut().fixed);
        }
        key(ryo_language::Column::ExpressionType(ryo_language::ExpressionTypeColumn::Id)) |file, words, key, rows, owner| {
            if file.syntax.completeness.syntax == SyntaxCompleteness::Incomplete {
                rows.partial(ReportText::from(INCOMPLETE), Missing::Any);
            }
            owner.typed(file);
            W::Projection::from((&owner.writer,&mut *rows)).keyed_types(&file.syntax,key,&file.buffers.types,words,&mut file.model.words.get_mut().fixed);
        }
}
