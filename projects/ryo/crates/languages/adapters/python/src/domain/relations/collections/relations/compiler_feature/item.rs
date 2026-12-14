//! Project the frontend-owned module flag; no linter visitation or source-order snapshots.
use crate::domain::model_names::interface::ModelNames as _;
use crate::domain::model_names::service::ModelNamesService;
use crate::types::IndexedFile;

use crate::domain::syntax::constants::{
    MODULE_FUTURE_ANNOTATIONS, MODULE_FUTURE_ANNOTATIONS_DISABLED,
    MODULE_FUTURE_ANNOTATIONS_ENABLED,
};
use ryo_language::{PropertyText, TreeText as _};
/// Read one explicit Python future-annotations flag, independent of native deferred annotations.
pub(super) struct CompilerFeatureItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> CompilerFeatureItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
/// Decode only the centralized syntax property vocabulary; missing/invalid remains unknown.
pub(crate) fn feature_flag(mode: PropertyText<'_>) -> Option<ryo_language::Flag> {
    match mode {
        PropertyText::Recorded(text) => match <&str>::from(text) {
            MODULE_FUTURE_ANNOTATIONS_ENABLED => Some(ryo_language::Flag::Raised),
            MODULE_FUTURE_ANNOTATIONS_DISABLED => Some(ryo_language::Flag::Lowered),
            _ => None,
        },
        PropertyText::Unrecorded => None,
    }
}

// The engine fills `compiler-feature` from the walked file: every row of the file, once.
impl<I: ryo_language::Instruments> ryo_language::FillItem for CompilerFeatureItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::CompilerFeature;

    ryo_language::fills! {
        method CompilerFeatureItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::CompilerFeature as ryo_language::RelationsItem>::Row;
            let memo = &mut file.model.words.get_mut().fixed;
            let mode = file.syntax.table.property_of(
                ryo_language::Position::from(0),
                MODULE_FUTURE_ANNOTATIONS,
            );
            match feature_flag(mode) {
                Some(enabled) => rows.write(Row {
                    file: file.syntax.file,
                    feature: ModelNamesService.fixed_word(words, memo, ryo_language::NameText::from(super::constants::FUTURE_ANNOTATIONS)),
                    enabled,
                }),
                None => rows.partial(
                    ryo_language::ReportText::from(super::constants::INCOMPLETE),
                    ryo_language::Missing::Any,
                ),
            }
        }
    }
}
