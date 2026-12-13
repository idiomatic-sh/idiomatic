//! Implementation of `Resolutions`: finds plain type names and enclosing declaration holders.

use super::interface::Resolutions;
use crate::domain::bindings::interface::Bindings as _;
use crate::domain::bindings::service::BindingsService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use ryo_language::{Cells as _, CellsService, NodeId, Position};

/// Whole-file resolves projection bound to the requesting worker.
#[derive(Debug)]
pub(crate) struct ResolutionsService<'i, I, N> {
    /// Kit selected when linking the provider.
    instruments: &'i I,
    /// Name operations selected at the provider root.
    names: &'i N,
}

impl<'i, I: ryo_language::Instruments, N: NameFacts> ResolutionsService<'i, I, N> {
    /// Borrow the worker kit for a requested file batch.
    pub(crate) const fn new(instruments: &'i I, names: &'i N) -> Self {
        Self { instruments, names }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts> Resolutions for ResolutionsService<'_, I, N> {
    fn resolves_rows(
        &self,
        file: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ResolvesRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ResolutionsService.resolves_rows)
            )));
        {
            let bindings = BindingsService::new(self.instruments, self.names);
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = SyntaxReadingService.word_sink(words, &mut word_buf);
            for at in FileViewService.of_kinds(file, &[Kind::Node(Node::TSTypeReference)]) {
                let Some(written) = self.plain_type_name(file, at) else {
                    continue;
                };
                let name = self.names.identifier(file, &mut words, written);
                let index = bindings.indexed(file, &file.model.bindings);
                let Some(definition) = bindings.declaration(file, &index, written) else {
                    continue;
                };
                rows.write(ryo_language::ResolvesRow {
                    occurrence: FileViewService.node_cell(file, at),
                    owner: self.holder(file, at),
                    name,
                    definition: FileViewService.node_cell(file, definition),
                    file: file.file,
                    span: FileViewService.span_at(file, at),
                });
            }
        }
        self.instruments.leave(start, &[]);
    }

    fn plain_type_name(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<Position> {
        if SyntaxReadingService.kind(tree, at) != Kind::Node(Node::TSTypeReference) {
            return None;
        }
        self.names
            .nodes(tree, at)
            .next()
            .filter(|name| SyntaxReadingService.kind(tree, *name) == Kind::Node(Node::Identifier))
    }

    fn holder(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        let mut above = at;
        while SyntaxReadingService.parent(tree, above) != above {
            above = SyntaxReadingService.parent(tree, above);
            if matches!(
                SyntaxReadingService.kind(tree, above),
                Kind::Node(
                    Node::ClassDeclaration
                        | Node::TSInterfaceDeclaration
                        | Node::TSTypeAliasDeclaration
                        | Node::TSEnumDeclaration
                        | Node::FunctionDeclaration
                        | Node::MethodDefinition
                )
            ) {
                return CellsService.node_id(tree.file, above);
            }
        }
        CellsService.node_id(tree.file, above)
    }
}
