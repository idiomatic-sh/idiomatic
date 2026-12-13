//! TypeScript assigns rows.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::nodes::types::Node;
use crate::domain::relations::interface::AssignmentReaders;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::syntax::types::Kind;

/// Reads the `assigns` rows of one TypeScript file from its syntax tree.
pub(crate) struct AssignsItem<I>(core::marker::PhantomData<I>);

// The engine fills `assigns` from the walked file: every row of the file, once.
ryo_language::fills! {
    AssignsItem<I> => ryo_language::Assigns, file('f, TypeScriptFile<'f, I>)
    readers(readers: AssignmentReaders) |file, _words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Assigns as ryo_language::RelationsItem>::Row;
        let file = &*file;
        for at in readers.views().of_kinds(
            file,
            &[
                Kind::Node(Node::VariableDeclarator),
                Kind::Node(Node::AssignmentExpression),
            ],
        ) {
            let Some(assigned) = readers.names().assignment(file, at) else {
                continue;
            };
            rows.write(Row {
                occurrence: readers.views().node_cell(file, at),
                binding: readers.views().node_cell(file, assigned.binding),
                value: readers.views().node_cell(file, assigned.value),
                owner: readers.scopes().owner(file, at),
                file: file.file,
                span: readers.views().span_at(file, assigned.value),
            });
        }
    }
}
