//! TypeScript decorates rows.

use crate::domain::decorations::interface::Decorations as _;
use crate::domain::decorations::service::DecorationsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::Integer;

/// Reads the `decorates` rows of one TypeScript file from its syntax tree.
pub(crate) struct DecoratesItem;

// The engine fills `decorates` from the walked file: every row of the file, once.
ryo_language::fills! {
    DecoratesItem => ryo_language::Decorates, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Decorates as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(file, &[Kind::Node(Node::Decorator)]) {
            let declaration = SyntaxReadingService.parent(file, at);
            rows.write(Row {
                occurrence: FileViewService.node_cell(file, at),
                declaration: FileViewService.node_cell(file, declaration),
                ordinal: Integer::from(
                    i64::try_from(
                        NameFactsService.nodes(file, declaration)
                            .take_while(|child| *child != at)
                            .filter(|child| {
                                SyntaxReadingService.kind(file, *child) == Kind::Node(Node::Decorator)
                            })
                            .count(),
                    )
                    .unwrap_or(i64::MAX),
                ),
                target: NameFactsService.target(file, &mut words, at),
                arguments: DecorationsService.arguments(file, &mut words, at),
                file: file.file,
                span: FileViewService.span_at(file, at),
            });
        }
    }
}
