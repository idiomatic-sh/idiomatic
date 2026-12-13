//! TypeScript reference rows.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::name_facts::types::NameReference;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::service::ScopesService;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `reference` rows of one TypeScript file from its syntax tree.
pub(crate) struct ReferenceItem<I>(core::marker::PhantomData<I>);

// The engine fills `reference` from the walked file: every row of the file, once.
ryo_language::fills! {
    ReferenceItem<I> => ryo_language::Reference, file('f, TypeScriptFile<'f, I>)
    readers(names: NameFacts) |file, words, rows, kit| {
        /// One row of the relation.
        type Row = <ryo_language::Reference as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(
            file,
            &[
                Kind::Node(Node::Identifier),
                Kind::Node(Node::MemberExpression),
                Kind::Node(Node::TSQualifiedName),
            ],
        ) {
            if names.referenced(file, at) != NameReference::Use {
                continue;
            }
            rows.write(Row {
                occurrence: FileViewService.node_cell(file, at),
                owner: ScopesService::new(kit, names).owner(file, at),
                target: names.target(file, &mut words, at),
                file: file.file,
                span: FileViewService.span_at(file, at),
            });
        }
    }
}
