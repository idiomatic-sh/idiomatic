//! TypeScript assigns rows.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::types::Kind;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `assigns` rows of one TypeScript file from its syntax tree.
pub(super) struct AssignsItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> AssignsItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `assigns` from the walked file: every row of the file, once.
impl<I> FillItem for AssignsItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = ryo_language::Assigns;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method AssignsItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <ryo_language::Assigns as RelationsItem>::Row;
            let file = &*file;
            for at in FileViewService.of_kinds(
                file,
                &[
                    Kind::Node(Node::VariableDeclarator),
                    Kind::Node(Node::AssignmentExpression),
                ],
            ) {
                let Some(assigned) = NameFactsService.assignment(file, at) else {
                    continue;
                };
                rows.write(Row {
                    occurrence: FileViewService.node_cell(file, at),
                    binding: FileViewService.node_cell(file, assigned.binding),
                    value: FileViewService.node_cell(file, assigned.value),
                    owner: ScopesService.owner(file, at),
                    file: file.file,
                    span: FileViewService.span_at(file, assigned.value),
                });
            }
        }
    }
}
