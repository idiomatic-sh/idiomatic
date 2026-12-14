//! TypeScript `static_call` rows.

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

/// Reads the `static-call` rows of one TypeScript file from its syntax tree.
pub(super) struct StaticCallItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> StaticCallItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `static-call` from the walked file: every row of the file, once.
impl<I> FillItem for StaticCallItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = ryo_language::StaticCall;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method StaticCallItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::StaticCall as RelationsItem>::Row;
            let file = &*file;
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(
                file,
                &[
                    Kind::Node(Node::CallExpression),
                    Kind::Node(Node::NewExpression),
                ],
            ) {
                let Some(callee) = NameFactsService.nodes(file, at).next() else {
                    continue;
                };
                rows.write(Row {
                    occurrence: FileViewService.node_cell(file, at),
                    owner: ScopesService.owner(file, at),
                    target: NameFactsService.target(file, &mut words, callee),
                    file: file.file,
                    span: FileViewService.span_at(file, callee),
                });
            }
        }
    }
}
