//! Implementation of `Resolutions`: finds plain type names and enclosing declaration holders.

use super::interface::Resolutions;
use crate::domain::bindings::interface::Bindings;
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::types::{SyntaxReaders, TypeScriptFile};
use crate::domain::name_facts::interface::NameFacts;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading;
use ryo_language::{NodeId, Position};

/// Whole-file resolves projection bound to the requesting worker.
#[derive(Debug)]
pub(crate) struct ResolutionsService<I, N, S, V, B> {
    /// Worker recorder.
    instruments: I,
    /// Name, syntax and file operations selected together at link time.
    readers: SyntaxReaders<N, S, V>,
    /// Declaration lookup.
    bindings: B,
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView, B: Bindings>
    ResolutionsService<I, N, S, V, B>
{
    /// Bind the reader to the selected worker and its dependencies.
    pub(crate) const fn new(instruments: I, readers: SyntaxReaders<N, S, V>, bindings: B) -> Self {
        Self {
            instruments,
            readers,
            bindings,
        }
    }
}

impl<I: ryo_language::Instruments, N: NameFacts, S: SyntaxReading, V: FileView, B: Bindings>
    Resolutions for ResolutionsService<I, N, S, V, B>
{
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
            let mut words = self.readers.syntax.word_sink(words, &mut word_buf);
            for at in self
                .readers
                .views
                .of_kinds(file, &[Kind::Node(Node::TSTypeReference)])
            {
                let Some(written) = self.plain_type_name(file, at) else {
                    continue;
                };
                let name = self.readers.names.identifier(file, &mut words, written);
                let index = bindings.indexed(file, &file.model.bindings);
                let Some(definition) = bindings.declaration(file, &index, written) else {
                    continue;
                };
                rows.write(ryo_language::ResolvesRow {
                    occurrence: self.readers.views.node_cell(file, at),
                    owner: self.holder(file, at),
                    name,
                    definition: self.readers.views.node_cell(file, definition),
                    file: file.file,
                    span: self.readers.views.span_at(file, at),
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
        if self.readers.syntax.kind(tree, at) != Kind::Node(Node::TSTypeReference) {
            return None;
        }
        self.readers
            .names
            .nodes(tree, at)
            .next()
            .filter(|name| self.readers.syntax.kind(tree, *name) == Kind::Node(Node::Identifier))
    }

    fn holder(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> NodeId {
        let mut above = at;
        while self.readers.syntax.parent(tree, above) != above {
            above = self.readers.syntax.parent(tree, above);
            if matches!(
                self.readers.syntax.kind(tree, above),
                Kind::Node(
                    Node::ClassDeclaration
                        | Node::TSInterfaceDeclaration
                        | Node::TSTypeAliasDeclaration
                        | Node::TSEnumDeclaration
                        | Node::FunctionDeclaration
                        | Node::MethodDefinition
                )
            ) {
                return self.readers.views.node_cell(tree, above);
            }
        }
        self.readers.views.node_cell(tree, above)
    }
}
