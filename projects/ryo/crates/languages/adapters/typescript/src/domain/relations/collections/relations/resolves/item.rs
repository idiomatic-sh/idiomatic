//! TypeScript `resolves` rows: each type reference to a single identifier, with the declaration, import or type parameter the parser's
//! semantic pass binds the name to where it is written.

use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptWalk;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::resolutions::interface::Resolutions as _;
use crate::domain::resolutions::service::ResolutionsService;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;

/// Reads the `resolves` rows of one TypeScript file from its syntax tree.
pub(crate) struct ResolvesItem;

// The engine fills `resolves` from the walked file: every row of the file, once.
ryo_language::fills! {
    ResolvesItem => ryo_language::Resolves, walk(TypeScriptWalk) |file, words, rows, kit| {
        /// One row of the relation.
        type Row = <ryo_language::Resolves as ryo_language::RelationsItem>::Row;
        let file = &*file;
        let bindings = BindingsService::new(kit);
        let mut word_buf = file.model.word_buf.borrow_mut();
        let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
        for at in FileViewService.of_kinds(file, &[Kind::Node(Node::TSTypeReference)]) {
            let Some(written) = ResolutionsService.plain_type_name(file, at) else {
                continue;
            };
            let name = NameFactsService.identifier(file, &mut words, written);
            let index = bindings.indexed(file, &file.model.bindings);
            let Some(definition) = bindings.declaration(file, &index, written) else {
                continue;
            };
            rows.write(Row {
                occurrence: FileViewService.node_cell(file, at),
                owner: ResolutionsService.holder(file, at),
                name,
                definition: FileViewService.node_cell(file, definition),
                file: file.file,
                span: FileViewService.span_at(file, at),
            });
        }
    }
}
