//! Write the configured Python target independently of syntax recovery.

use crate::domain::relations::types::PythonFile;

/// Reads the parser target configured for the current source.
pub(crate) struct LanguageTargetItem<I>(core::marker::PhantomData<I>);

// The engine fills `language-target` from the walked file: every row of the file, once.
ryo_language::fills! {
    LanguageTargetItem<I> => ryo_language::LanguageTarget, file('f, PythonFile<'f, I>) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::LanguageTarget as ryo_language::RelationsItem>::Row;
        rows.write(Row {
            file: file.syntax.file,
            major: ryo_language::Integer::from(file.target.major.0),
            minor: ryo_language::Integer::from(file.target.minor.0),
        });
    }
}
