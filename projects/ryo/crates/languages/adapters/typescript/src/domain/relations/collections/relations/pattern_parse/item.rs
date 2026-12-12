//! TypeScript `pattern_parse` rows: the outcome of each regular-expression pattern the file carries, as the language's library read it.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::{PatternFlagStatus, TypeScriptWalk};
use crate::domain::nodes::types::Node;
use crate::domain::patterns::constants::{MALFORMED, MALFORMED_FLAGS, PARSED};
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::{NO_SYMBOL, NameText};

/// Reads the `pattern-parse` rows of one TypeScript file from its syntax tree.
pub(crate) struct PatternParseItem;

// The engine fills `pattern-parse` from the walked file: what the library made of each pattern a carrier gives it.
ryo_language::fills! {
    PatternParseItem => ryo_language::PatternParse, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::PatternParse as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let Some(patterns) = file.patterns else {
            return;
        };
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for fact in &patterns.carriers {
            if SyntaxReadingService.kind(file, fact.host) != Kind::Node(Node::Literal) {
                continue;
            }
            let outcome = match (&fact.refusal, fact.flag_status) {
                (None, _) => PARSED,
                (Some(_), PatternFlagStatus::Accepted) => MALFORMED,
                (Some(_), PatternFlagStatus::Refused) => MALFORMED_FLAGS,
            };
            let derived = |sink: &mut WordSink<'_>, text: &str| {
                SyntaxReadingService.derived(sink, NameText::from(text))
            };
            rows.write(Row {
                carrier: FileViewService.node_cell(file, fact.host),
                flags: derived(&mut words, &fact.flags.0),
                outcome: derived(&mut words, outcome),
                error: fact
                    .refusal
                    .as_ref()
                    .map_or(NO_SYMBOL, |message| derived(&mut words, &message.0)),
                file: file.file,
                span: fact
                    .place
                    .unwrap_or_else(|| FileViewService.span_at(file, fact.host)),
            });
        }
    }
}
