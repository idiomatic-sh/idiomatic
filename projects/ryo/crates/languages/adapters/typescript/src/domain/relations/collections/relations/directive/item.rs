//! TypeScript `directive` rows: the directives of a prologue, by the word between their quotes.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::nodes::types::Node;
use crate::domain::prologues::interface::Prologues as _;
use crate::domain::prologues::service::ProloguesService;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `directive` rows of one TypeScript file from its syntax tree.
pub(crate) struct DirectiveItem;

// The engine fills `directive` from the walked file: every row of the file, once.
ryo_language::fills! {
    DirectiveItem => ryo_language::Directive, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Directive as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(file, &[Kind::Node(Node::ExpressionStatement)]) {
            let Some(word) = ProloguesService.directive(file, &mut words, at) else {
                continue;
            };
            rows.write(Row {
                file: file.file,
                span: FileViewService.span_at(file, at),
                kind: word,
                text: ProloguesService.argument(file, &mut words),
            });
        }
    }
}
