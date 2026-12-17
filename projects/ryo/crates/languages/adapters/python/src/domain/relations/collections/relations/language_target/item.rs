//! Write the configured Python target independently of syntax recovery.
use crate::domain::model_view::types::PythonFile;
use ryo_language::LanguageTarget;

/// Reads the parser target configured for the current source.
pub(super) struct LanguageTargetItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> LanguageTargetItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `language-target` from the walked file: every row of the file, once.
ryo_language::fills! {
    LanguageTargetItem<I> => LanguageTarget, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            /// One row of the relation.
            type Row = <LanguageTarget as ryo_language::RelationsItem>::Row;
            rows.write(Row {
                file: file.syntax.file,
                major: ryo_language::Integer::from(file.target.major.0),
                minor: ryo_language::Integer::from(file.target.minor.0),
            });
        }
}
