//! TypeScript annotates rows.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `annotates` rows of one TypeScript file from its syntax tree.
pub(crate) struct AnnotatesItem;

// The engine fills `annotates` from the walked file: every row of the file, once.
ryo_language::fills! {
    AnnotatesItem => ryo_language::Annotates, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Annotates as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(file, &[Kind::Node(Node::TSTypeAnnotation)]) {
            let Some(annotation) = NameFactsService.nodes(file, at).next() else {
                continue;
            };
            rows.write(Row {
                occurrence: FileViewService.node_cell(file, at),
                owner: FileViewService.node_cell(file, SyntaxReadingService.parent(file, at)),
                annotation: NameFactsService.written(file, &mut words, annotation),
                file: file.file,
                span: FileViewService.span_at(file, annotation),
            });
        }
    }
}
