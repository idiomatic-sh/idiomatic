//! Project the frontend-owned module flag; no linter visitation or source-order snapshots.
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_view::types::PythonFile;
use crate::domain::syntax::{constants::MODULE_FUTURE_ANNOTATIONS, types::RecordedAnnotations};
use ryo_language::CompilerFeature;
use ryo_language::TreeLookupServicePort as TreeLookup;

/// Read one explicit Python future-annotations flag, independent of native deferred annotations.
pub(super) struct CompilerFeatureItem<I, Voc, Q> {
    /// Resolves syntax properties on the current file.
    lookup: Q,
    /// Worker-selected spelling operations.
    spelling: Voc,
    /// Recorder selected by the worker.
    instruments: I,
}

impl<Q: TreeLookup, Voc: NameBatchServicePort, I> CompilerFeatureItem<I, Voc, Q> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(lookup: Q, spelling: Voc, instruments: I) -> Self {
        Self {
            lookup,
            spelling,
            instruments,
        }
    }
}
// The engine fills `compiler-feature` from the walked file: every row of the file, once.
ryo_language::fills! {
    CompilerFeatureItem<I, Voc: NameBatchServicePort, Q: TreeLookup> => CompilerFeature, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <CompilerFeature as ryo_language::RelationsItem>::Row;
            let memo = &mut file.model.words.get_mut().fixed;
            let mode = owner.lookup.property_of(file.syntax.table,
                ryo_language::Position::from(0),
                MODULE_FUTURE_ANNOTATIONS,
            );
            match RecordedAnnotations::from(mode).0 {
                Some(enabled) => rows.write(Row {
                    file: file.syntax.file,
                    feature: owner.spelling.fixed_word(words, memo, ryo_language::NameText::from(super::constants::FUTURE_ANNOTATIONS)),
                    enabled,
                }),
                None => rows.partial(
                    ryo_language::ReportText::from(super::constants::INCOMPLETE),
                    ryo_language::Missing::Any,
                ),
            }
        }
}
