//! TypeScript parameter rows.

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

/// Reads the `parameter` rows of one TypeScript file from its syntax tree.
pub(crate) struct ParameterItem;

// The engine fills `parameter` from the walked file: every row of the file, once.
ryo_language::fills! {
    ParameterItem => ryo_language::Parameter, walk(TypeScriptWalk) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Parameter as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::FunctionDeclaration),
                Kind::Node(Node::FunctionExpression),
                Kind::Node(Node::ArrowFunctionExpression),
                Kind::Node(Node::TSDeclareFunction),
                Kind::Node(Node::TSEmptyBodyFunctionExpression),
            ],
        ) {
            for (ordinal, parameter) in NameFactsService.parameters(file, at).enumerate() {
                rows.write(Row {
                    id: FileViewService.node_cell(file, parameter),
                    kind: SyntaxReadingService.parameter_kind(file, parameter),
                    refinement: SyntaxReadingService.kind_symbol(file, &mut words, parameter),
                    name: NameFactsService.parameter_name(file, &mut words, parameter),
                    ordinal: Integer::from(i64::try_from(ordinal).unwrap_or(i64::MAX)),
                    owner: FileViewService.node_cell(file, at),
                    file: file.file,
                    span: FileViewService.span_at(file, parameter),
                });
            }
        }
    }
}
