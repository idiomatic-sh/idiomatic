//! TypeScript `pattern_syntax` rows: every element of the regular-expression patterns the file carries.

use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::patterns::interface::Patterns as _;
use crate::domain::patterns::service::PatternsService;

/// Reads the `pattern-syntax` rows of one TypeScript file from its lazily parsed regex patterns.
pub(crate) struct PatternSyntaxItem;

// The engine fills `pattern-syntax` from the walked file: every element of every pattern under a carrier.
ryo_language::fills! {
    PatternSyntaxItem => ryo_language::PatternSyntax, walk(TypeScriptWalk) |file, words, rows, kit| {
        PatternsService::new(kit).pattern_syntax_rows(file,words,rows);
    }
}
