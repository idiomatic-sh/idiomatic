//! TypeScript `pattern_syntax` rows: every element of the regular-expression patterns the file carries.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::patterns::interface::Patterns as _;
use crate::domain::relations::interface::ReadPatterns;

/// Reads the `pattern-syntax` rows of one TypeScript file from its lazily parsed regex patterns.
pub(crate) struct PatternSyntaxItem<I>(core::marker::PhantomData<I>);

// The engine fills `pattern-syntax` from the walked file: every element of every pattern under a carrier.
ryo_language::fills! {
    PatternSyntaxItem<I> => ryo_language::PatternSyntax, file('f, TypeScriptFile<'f, I>)
    readers(readers: ReadPatterns) |file, words, rows| {
        readers.patterns().pattern_syntax_rows(file,words,rows);
    }
}
