//! TypeScript `pattern_child` rows: the edges of the regular-expression patterns the file carries, in pattern order.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{PatternNesting, TypeScriptWalk};
use crate::domain::patterns::interface::Patterns as _;
use crate::domain::patterns::service::PatternsService;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::Integer;

/// Reads the `pattern-child` rows of one TypeScript file from its lazily parsed regex patterns.
pub(crate) struct PatternChildItem;

// The engine fills `pattern-child` from the walked file: every element of a pattern under another of its own.
ryo_language::fills! {
    PatternChildItem => ryo_language::PatternChild, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::PatternChild as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let Some(patterns) = file.patterns else {
            return;
        };
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for element in &patterns.elements {
            if element.nesting != PatternNesting::Nested {
                continue;
            }
            rows.write(Row {
                parent: FileViewService.node_cell(file, element.parent),
                child: FileViewService.node_cell(file, element.id),
                ordinal: Integer::from(i64::from(u32::from(element.ordinal))),
                field: PatternsService.field(&mut words, element),
                file: file.file,
            });
        }
    }
}
