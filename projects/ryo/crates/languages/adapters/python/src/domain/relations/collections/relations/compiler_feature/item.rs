//! Project the frontend-owned module flag; no linter visitation or source-order snapshots.
use crate::domain::annotation_evaluation::interface::AnnotationEvaluation as _;
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::relations::types::PythonFile;

/// Read one explicit Python future-annotations flag, independent of native deferred annotations.
pub(crate) struct CompilerFeatureItem<I>(core::marker::PhantomData<I>);
// The engine fills `compiler-feature` from the walked file: every row of the file, once.
ryo_language::fills! {
    CompilerFeatureItem<I> => ryo_language::CompilerFeature, file('f, PythonFile<'f, I>) readers(readers: crate::domain::keyed_rows::interface::ReadNames) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::CompilerFeature as ryo_language::RelationsItem>::Row;
        let memo = &mut file.model.words.get_mut().fixed;
        match file.evaluations.future_annotations(file.syntax.table) {
            Some(enabled) => rows.write(Row {
                file: file.syntax.file,
                feature: readers.names().fixed_word(words, memo, ryo_language::NameText::from(super::constants::FUTURE_ANNOTATIONS)),
                enabled,
            }),
            None => rows.partial(
                ryo_language::ReportText::from(super::constants::INCOMPLETE),
                ryo_language::Missing::Any,
            ),
        }
    }
}
