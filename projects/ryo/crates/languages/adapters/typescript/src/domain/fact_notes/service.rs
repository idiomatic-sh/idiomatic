//! Extract import notes from a worker's syntax reader.

use super::interface::FactNotesServicePort;
use super::types::{ImportNote, ImportSpelling, Note, Specifier};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::domain::tokens::types::Token;
use ryo_language::{NameText, Offset, Position};

/// Extractor bound to one worker's syntax reader and measurements.
#[derive(Debug)]
pub(super) struct FactNotesService<S, I> {
    /// Traversal over the finalized file tree.
    syntax: S,
    /// Measures each requested note.
    instruments: I,
}

impl<S: SyntaxReadingServicePort<Instruments = I>, I: ryo_language::Instruments>
    FactNotesService<S, I>
{
    /// Bind collaborators once per worker.
    pub(super) const fn new(syntax: S, instruments: I) -> Self {
        Self {
            syntax,
            instruments,
        }
    }

    /// Decoded string value of a string literal node at `at`, if any.
    fn string_at<'a>(
        &self,
        tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<NameText<'a>> {
        let token = self
            .syntax
            .children(tree, at)
            .find(|child| self.syntax.kind(tree, *child) == Kind::Token(Token::String))?;
        self.syntax.decoded_of(tree, token)
    }

    /// Extracts an `ImportNote` if `at` is an import/export declaration carrying a string module specifier.
    fn import_of(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<ImportNote> {
        let element_kind = self.syntax.kind(tree, at);
        let holder = if matches!(
            element_kind,
            Kind::Node(
                Node::ImportDeclaration
                    | Node::ExportAllDeclaration
                    | Node::ExportNamedDeclaration
                    | Node::ImportExpression
            )
        ) {
            at
        } else if element_kind == Kind::Node(Node::TSImportEqualsDeclaration) {
            self.syntax.nodes(tree, at).find(|each| {
                self.syntax.kind(tree, *each) == Kind::Node(Node::TSExternalModuleReference)
            })?
        } else {
            return None;
        };
        let specifier = self
            .syntax
            .nodes(tree, holder)
            .find_map(|each| self.string_at(tree, each))?;
        let (start, end) = (self.syntax.start_of(tree, at), self.syntax.end_of(tree, at));
        Some(ImportNote {
            specifier: Specifier(<&str>::from(specifier).into()),
            start,
            end,
            text: spelled(tree, start, end),
        })
    }
}

/// Source text in `start..end` with all whitespace stripped.
fn spelled(
    tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
    start: Offset,
    end: Offset,
) -> ImportSpelling {
    let text = <&[u8]>::from(tree.source)
        .get(
            usize::try_from(u32::from(start)).unwrap_or(usize::MAX)
                ..usize::try_from(u32::from(end)).unwrap_or(usize::MAX),
        )
        .map(String::from_utf8_lossy)
        .unwrap_or_default();
    ImportSpelling(text.split_whitespace().collect::<String>().into())
}

impl<S: SyntaxReadingServicePort<Instruments = I>, I: ryo_language::Instruments>
    FactNotesServicePort for FactNotesService<S, I>
{
    fn noted(&self, tree: &TypeScriptFile<'_, impl ryo_language::Instruments>) -> Note {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(FactNotesService.noted)
            )));
        let imports = self
            .syntax
            .positions(tree)
            .filter_map(|at| self.import_of(tree, at))
            .collect();
        let note = Note { imports };
        self.instruments.leave(start, &[]);
        note
    }
}
