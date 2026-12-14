//! Implementation of `ResolutionsServicePort`: finds plain type names and enclosing declaration holders.

use super::interface::ResolutionsServicePort;
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use ryo_language::{Cells as _, CellsService, NodeId, Position};

/// Reads resolutions with the dependencies selected for this worker.
#[derive(Clone, Debug)]
pub(super) struct ResolutionsService<I, V, S, N, B> {
    /// Recorder selected when constructing the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
    /// Worker-bound syntax reading operations.
    syntax: S,
    /// Worker-bound name facts operations.
    names: N,
    /// Worker-bound bindings operations.
    bindings: B,
}

impl<I, V, S, N, B> ResolutionsService<I, V, S, N, B>
where
    I: ryo_language::Instruments,
{
    /// Bind the worker's inputs without touching file storage.
    pub(super) const fn new(instruments: I, views: V, syntax: S, names: N, bindings: B) -> Self {
        Self {
            instruments,
            views,
            syntax,
            names,
            bindings,
        }
    }
}

impl<I, V, S, N, B> ResolutionsServicePort for ResolutionsService<I, V, S, N, B>
where
    I: ryo_language::Instruments,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    N: NameFactsServicePort<Instruments = I>,
    B: BindingsServicePort<Instruments = I>,
{
    type Instruments = I;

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
            let bindings = &self.bindings;
            let mut word_buf = file.model.word_buf.borrow_mut();
            let mut words = self.syntax.word_sink(words, &mut word_buf);
            for at in self
                .views
                .of_kinds(file, &[Kind::Node(Node::TSTypeReference)])
            {
                let Some(written) = self.plain_type_name(file, at) else {
                    continue;
                };
                let name = self.names.identifier(file, &mut words, written);
                let index = bindings.indexed(file, &file.model.bindings);
                let Some(definition) = bindings.declaration(file, &index, written) else {
                    continue;
                };
                rows.write(ryo_language::ResolvesRow {
                    occurrence: self.views.node_cell(file, at),
                    owner: self.holder(file, at),
                    name,
                    definition: self.views.node_cell(file, definition),
                    file: file.file,
                    span: self.views.span_at(file, at),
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
        if self.syntax.kind(tree, at) != Kind::Node(Node::TSTypeReference) {
            return None;
        }
        self.names
            .nodes(tree, at)
            .next()
            .filter(|name| self.syntax.kind(tree, *name) == Kind::Node(Node::Identifier))
    }

    fn holder(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        let mut above = at;
        while self.syntax.parent(tree, above) != above {
            above = self.syntax.parent(tree, above);
            if matches!(
                self.syntax.kind(tree, above),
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
