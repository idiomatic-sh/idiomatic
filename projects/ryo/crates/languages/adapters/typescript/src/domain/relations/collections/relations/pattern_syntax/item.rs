//! TypeScript `pattern_syntax` rows: every element of the regular-expression patterns the file carries.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::patterns::interface::Patterns as _;
use crate::domain::patterns::service::PatternsService;
use crate::domain::syntax::service::kind_name;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `pattern-syntax` rows of one TypeScript file from its lazily parsed regex patterns.
pub(crate) struct PatternSyntaxItem;

// The engine fills `pattern-syntax` from the walked file: every element of every pattern under a carrier.
ryo_language::fills! {
    PatternSyntaxItem => ryo_language::PatternSyntax, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::PatternSyntax as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let Some(patterns) = file.patterns else {
            return;
        };
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for element in &patterns.elements {
            let kind = SyntaxReadingService.derived(&mut words, kind_name(Kind::Pattern(element.kind)));
            let text = PatternsService.text(file, &mut words, element);
            rows.write(Row {
                id: FileViewService.node_cell(file, element.id),
                carrier: FileViewService.node_cell(file, element.carrier),
                kind,
                text,
                value: element.value,
                file: file.file,
                span: element.span,
            });
        }
    }
}
