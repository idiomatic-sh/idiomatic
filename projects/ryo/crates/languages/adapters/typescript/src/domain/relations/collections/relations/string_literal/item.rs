//! TypeScript `string_literal` rows from its standard syntax tree: string literals, and template literals with no substitution,
//! each with the value the parser decoded (a template's cooked value).

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `string-literal` rows of one TypeScript file from its syntax tree.
pub(super) struct StringLiteralItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> StringLiteralItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `string-literal` from the walked file: every row of the file, once.
impl<I> FillItem for StringLiteralItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = ryo_language::StringLiteral;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method StringLiteralItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::StringLiteral as RelationsItem>::Row;
            let file = &*file;
            let mut word_buf = file.model.word_buf.borrow_mut();
            // FillItem has no worker receiver. Keep its static reader explicit until that contract changes.
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(
                file,
                &[
                    Kind::Node(Node::Literal),
                    Kind::Node(Node::TemplateLiteral),
                ],
            ) {
                let Some(value) = NameFactsService.string(file, &mut words, at) else {
                    continue;
                };
                rows.write(Row {
                    occurrence: FileViewService.node_cell(file, at),
                    owner: ScopesService.owner(file, at),
                    value,
                    file: file.file,
                    span: FileViewService.span_at(file, at),
                    import: SyntaxReadingService.specifier(file, at),
                });
            }
        }
    }
}
