//! TypeScript reference rows.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::types::NameReference;
use crate::domain::nodes::types::Node;
use crate::domain::relations::interface::ReferenceReaders;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;

/// Reads the `reference` rows of one TypeScript file from its syntax tree.
pub(crate) struct ReferenceItem<I>(core::marker::PhantomData<I>);

// The engine fills `reference` from the walked file: every row of the file, once.
ryo_language::fills! {
    ReferenceItem<I> => ryo_language::Reference, file('f, TypeScriptFile<'f, I>)
    readers(readers: ReferenceReaders) |file, words, rows| {
        /// One row of the relation.
        type Row = <ryo_language::Reference as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = readers.syntax().word_sink(words, &mut word_buf);
        for at in readers.views().of_kinds(
            file,
            &[
                Kind::Node(Node::Identifier),
                Kind::Node(Node::MemberExpression),
                Kind::Node(Node::TSQualifiedName),
            ],
        ) {
            if readers.names().referenced(file, at) != NameReference::Use {
                continue;
            }
            rows.write(Row {
                occurrence: readers.views().node_cell(file, at),
                owner: readers.scopes().owner(file, at),
                target: readers.names().target(file, &mut words, at),
                file: file.file,
                span: readers.views().span_at(file, at),
            });
        }
    }
}
