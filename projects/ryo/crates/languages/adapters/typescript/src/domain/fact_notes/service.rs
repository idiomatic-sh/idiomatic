//! Implementation of `FactNotes`: extracts per-file import notes and identifies specifier string literals.

use super::interface::{ExtractNote, FactNotes};
use super::types::NoteExtractor;
use super::types::{ImportNote, ImportSpelling, Note, Specifier};
use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::constants::REQUIRE;
use crate::domain::name_facts::interface::NameFacts as _;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax_reading::interface::SyntaxReading as _;
use crate::domain::syntax_reading::service::SyntaxReadingService;
use crate::domain::tokens::types::Token;
use ryo_language::{Flag, NameText, Offset, Position};

/// Stateless service implementing `FactNotes`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FactNotesService;

/// Decoded string value of a string literal node at `at`, if any.
fn string_at<'a>(
    tree: &'a TypeScriptFile<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Option<NameText<'a>> {
    let token = SyntaxReadingService
        .children(tree, at)
        .find(|child| SyntaxReadingService.kind(tree, *child) == Kind::Token(Token::String))?;
    SyntaxReadingService.decoded_of(tree, token)
}

/// Extracts an `ImportNote` if `at` is an import/export declaration carrying a string module specifier.
fn import_of(
    tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
    at: Position,
) -> Option<ImportNote> {
    let element_kind = SyntaxReadingService.kind(tree, at);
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
        NameFactsService.nodes(tree, at).find(|each| {
            SyntaxReadingService.kind(tree, *each) == Kind::Node(Node::TSExternalModuleReference)
        })?
    } else {
        return None;
    };
    let specifier = NameFactsService
        .nodes(tree, holder)
        .find_map(|each| string_at(tree, each))?;
    let (start, end) = (
        SyntaxReadingService.start_of(tree, at),
        SyntaxReadingService.end_of(tree, at),
    );
    Some(ImportNote {
        specifier: Specifier(<&str>::from(specifier).into()),
        start,
        end,
        text: spelled(tree, start, end),
    })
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

impl<I: ryo_language::Instruments> ExtractNote for NoteExtractor<I> {
    fn noted(&self, tree: &TypeScriptFile<'_, impl ryo_language::Instruments>) -> Note {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NoteExtractor.noted)
            )));
        let imports = SyntaxReadingService
            .positions(tree)
            .filter_map(|at| import_of(tree, at))
            .collect();
        let note = Note { imports };
        self.instruments.leave(start, &[]);
        note
    }
}

impl FactNotes for FactNotesService {
    type Extractor<I: ryo_language::Instruments> = NoteExtractor<I>;

    fn extractor<I>(&self, instruments: I) -> Self::Extractor<I>
    where
        I: ryo_language::Instruments,
    {
        NoteExtractor { instruments }
    }

    fn specifier(
        &self,
        tree: &TypeScriptFile<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Flag {
        let enclosing = SyntaxReadingService.parent(tree, at);
        let enclosing_kind = SyntaxReadingService.kind(tree, enclosing);
        let imports = if matches!(
            enclosing_kind,
            Kind::Node(
                Node::ImportDeclaration
                    | Node::ExportAllDeclaration
                    | Node::ExportNamedDeclaration
                    | Node::ImportExpression
                    | Node::TSExternalModuleReference
                    | Node::TSImportType
            )
        ) {
            true
        } else if enclosing_kind == Kind::Node(Node::TSLiteralType) {
            SyntaxReadingService.kind(tree, SyntaxReadingService.parent(tree, enclosing))
                == Kind::Node(Node::TSImportType)
        } else if enclosing_kind == Kind::Node(Node::CallExpression) {
            let mut parts = NameFactsService.nodes(tree, enclosing);
            parts.next().is_some_and(|callee| {
                SyntaxReadingService.kind(tree, callee) == Kind::Node(Node::Identifier)
                    && NameFactsService.text(tree, callee).0 == REQUIRE
            }) && parts.next() == Some(at)
        } else {
            false
        };
        if imports { Flag::Raised } else { Flag::Lowered }
    }
}
