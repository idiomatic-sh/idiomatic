//! Write the configured Python target independently of syntax recovery.
use crate::types::IndexedFile;
use ryo_language::{FillItem, Instruments, LanguageTarget};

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
impl<I: Instruments> FillItem for LanguageTargetItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = LanguageTarget;

    ryo_language::fills! {
        method LanguageTargetItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <LanguageTarget as ryo_language::RelationsItem>::Row;
            rows.write(Row {
                file: file.syntax.file,
                major: ryo_language::Integer::from(file.target.major.0),
                minor: ryo_language::Integer::from(file.target.minor.0),
            });
        }
    }
}
