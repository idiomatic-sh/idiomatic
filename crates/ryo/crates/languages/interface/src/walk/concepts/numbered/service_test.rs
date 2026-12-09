//! Unit tests for `NumberedWalk` validation, token spelling, and walk error mapping.

use super::service::token_word;
use super::types::NumberedWalk;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::errors::FixedNamesError;
use crate::author::types::{
    ByteSlice, Bytes, FilePath, FixedNames, FixedWord, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, SourcePath,
};
use crate::connection::concepts::file_project::interface::FileProject;
use crate::connection::concepts::file_visit::interface::FileVisit;
use crate::connection::concepts::language_connection::interface::WalkEngine as _;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::interface::Fillers;
use crate::connection::types::{
    Coverage, FieldRequest, FileCompleteness, FileRelation, FileRows, FillCompleteness,
    LanguageNaming, NamedRequest, NoteRequest, ProjectUse, Recognition, RelationNeeds,
    VisitRequest, WalkRequest,
};
use crate::walk::constants::NO_CONFIGURATION;
use crate::walk::interface::WalkUseCase;
use instrumentation::Off;
use ryo_operators::{RenderOutcome, RenderRequest, TextCarriage};
use ryo_relations::{
    AbsenceCause, Expansions, FileId, NO_SYMBOL, OptionalCapability, Relation, UnknownName,
};
use ryo_symbols::Dictionary;
use ryo_table::{Count, NameText, Offset, Position, TableFill};
use ryo_tree::{FileTree, FileTreeWriter, KindBits, NO_FIELD, TreeWrite as _, tree_write};
use std::path::Path;

macro_rules! stub_walk {
    ($name:ident, fixed: $fixed:expr, outcome: $outcome:expr) => {
        struct $name;

        impl Fillers for $name {
            type File<'f> = ();
            ryo_relations::each_relation!(crate::no_fillers);
            fn completeness(_: &()) -> FileCompleteness {
                FileCompleteness {
                    syntax: SyntaxCompleteness::Complete,
                    lexical: SyntaxCompleteness::Complete,
                }
            }
            fn coverage(_: Relation) -> Coverage {
                Coverage::Absent(AbsenceCause::NoSuchConstruct)
            }
            fn fills_are_complete(_: &mut ()) -> FillCompleteness {
                FillCompleteness::Complete
            }
            fn named(
                _: &mut (),
                request: NamedRequest<'_, '_>,
                _: &mut [&mut dyn TableFill],
            ) -> Vec<Result<FileRows, WalkError>> {
                request
                    .relations
                    .iter()
                    .map(|_| Err(WalkError::Unsupported))
                    .collect()
            }
            fn notes(_: &mut (), _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}
            fn render(
                _: &mut (),
                _: RenderRequest<'_>,
                _: &mut Dictionary,
            ) -> Result<RenderOutcome, WalkError> {
                Ok(RenderOutcome::NotApplicable)
            }
            fn spells(kind: KindBits) -> TextCarriage {
                if u16::from(kind) == 2_u16 {
                    TextCarriage::Carries
                } else {
                    TextCarriage::Omitted
                }
            }
            fn vocabulary() -> WalkVocabulary {
                WalkVocabulary {
                    kinds: WalkKinds(vec![
                        NameText::from("blank"),
                        NameText::from("group"),
                        NameText::from("word"),
                    ]),
                    fields: FieldNames(vec![NameText::from("")]),
                    fixed: FixedNames($fixed),
                }
            }
        }

        impl WalkUseCase for $name {
            type Scratch = ();
            const KIND_COUNT: Count =
                ryo_table::table::service::count_from_le_bytes(4_usize.to_le_bytes());
            fn capabilities(&self) -> &'static [OptionalCapability] {
                &[]
            }
            fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
                NO_CONFIGURATION
            }
            fn includes_expansions(&self, _: Relation) -> Expansions {
                Expansions::Excluded
            }
            fn named_declarations(&self) -> &'static [FileRelation] {
                &[]
            }
            fn recognizes(&self, _: SourcePath<'_>, _: LanguageNaming) -> Recognition {
                Recognition::Reads
            }
            fn skips(&self) -> &'static [SkippedDirectory] {
                &[]
            }
            fn source_words(&self) -> SourceWords {
                SourceWords::Undeclared
            }
            fn unknown_reasons(&self) -> &'static [UnknownName] {
                &[]
            }
            fn uses_project(&self) -> ProjectUse {
                ProjectUse::Ignores
            }
            fn walk(
                &self,
                _: WalkRequest<'_>,
                _: RelationNeeds<'_>,
                _: &mut FileTreeWriter<'_>,
                _: &mut (),
                _: &mut impl FileVisit,
            ) -> Result<(), WalkError> {
                $outcome
            }
        }
    };
}

stub_walk!(SpelledWalk, fixed: vec![NameText::from("alpha")], outcome: Err(WalkError::Library));
stub_walk!(
    DuplicateFixedWalk,
    fixed: vec![NameText::from("alpha"), NameText::from("beta"), NameText::from("alpha")],
    outcome: Err(WalkError::Unsupported)
);
stub_walk!(
    EmptyFixedWalk,
    fixed: vec![NameText::from("alpha"), NameText::from("")],
    outcome: Err(WalkError::Unsupported)
);
stub_walk!(
    ZeroVisitWalk,
    fixed: vec![NameText::from("alpha")],
    outcome: Ok(())
);

#[test]
fn only_a_leaf_has_text_whatever_the_kind() {
    let mut tree = FileTree::default();
    let mut writer = tree_write::service::writer(&mut tree, Count::from(4_usize));
    writer.enter_node(KindBits::from(1_u16), NO_FIELD, Offset::from(0_u32));
    writer.enter_node(KindBits::from(2_u16), NO_FIELD, Offset::from(0_u32));
    writer.token(
        KindBits::from(2_u16),
        NO_FIELD,
        Offset::from(0_u32),
        Offset::from(3_u32),
    );
    writer.leave_node(Offset::from(3_u32));
    writer.enter_node(KindBits::from(2_u16), NO_FIELD, Offset::from(0_u32));
    writer.leave_node(Offset::from(3_u32));
    writer.leave_node(Offset::from(3_u32));
    let finished = tree_write::service::finished(&mut writer);

    let source = ByteSlice::from(&b"one"[..]);
    let mut symbols = Symbols::default();
    let mut word = |at: u32| {
        token_word(
            finished,
            source,
            &mut symbols,
            Position::from(at),
            SpelledWalk::spells(KindBits::from(2_u16)),
        )
    };
    assert_eq!(word(1_u32), NO_SYMBOL, "node with children has no text");
    assert_ne!(
        word(2_u32),
        NO_SYMBOL,
        "childless node of spelled kind has text"
    );
    assert_ne!(word(3_u32), NO_SYMBOL, "token of spelled kind has text");
}

#[test]
fn a_language_whose_fixed_names_repeat_is_refused_at_link() {
    let result = NumberedWalk::new(DuplicateFixedWalk, Off);
    assert_eq!(
        result.err(),
        Some(FixedNamesError::Twice {
            first: FixedWord::from(0_u32),
            again: FixedWord::from(2_u32),
        }),
        "duplicate fixed names are refused with Twice"
    );
}

#[test]
fn a_vocabulary_that_states_a_fixed_name_twice_is_refused_naming_it() {
    let result = NumberedWalk::new(DuplicateFixedWalk, Off);
    assert_eq!(
        result.err().map(|error| error.to_string()),
        Some("the fixed name at place 2 is stated before, at place 0".to_owned()),
        "duplicate fixed name prints build 139 error text"
    );
}

#[test]
fn an_empty_fixed_name_is_refused_at_link() {
    let result = NumberedWalk::new(EmptyFixedWalk, Off);
    assert_eq!(
        result.err(),
        Some(FixedNamesError::Empty {
            place: FixedWord::from(1_u32),
        }),
        "empty fixed name is refused with Empty"
    );
}

struct NoProject(ProjectSearchScope);

impl FileProject for NoProject {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

#[test]
fn a_parser_failure_is_answered_as_unsupported_through_numbered_walk() {
    let walk = NumberedWalk::new(SpelledWalk, Off);
    assert!(walk.is_ok(), "valid vocabulary constructs NumberedWalk");
    if let Ok(walk) = walk {
        let mut reader = walk.open();
        let mut tree = FileTree::default();
        let mut symbols = Symbols::default();
        let project = NoProject(ProjectSearchScope::Undeclared);
        let request = WalkRequest {
            path: SourcePath::from("bad.src"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(&b"bad"[..]),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Unwanted,
        };
        let visited = reader.visit(
            VisitRequest {
                request,
                needs: RelationNeeds(&[]),
                named: &[],
                project: &project,
            },
            &mut tree,
            &mut symbols,
            &mut |_, _| {},
        );
        assert_eq!(
            visited,
            Err(WalkError::Unsupported),
            "numbered visit maps parser failure to WalkError::Unsupported"
        );
        assert_eq!(
            WalkError::Unsupported.to_string(),
            "the language does not read this file",
            "Unsupported prints build 139 message"
        );
    }
}

#[test]
fn a_walk_that_returns_ok_without_calling_visit_is_refused_as_unsupported() {
    let walk = NumberedWalk::new(ZeroVisitWalk, Off);
    assert!(walk.is_ok(), "valid vocabulary constructs NumberedWalk");
    if let Ok(walk) = walk {
        let mut reader = walk.open();
        let mut tree = FileTree::default();
        let mut symbols = Symbols::default();
        let project = NoProject(ProjectSearchScope::Undeclared);
        let request = WalkRequest {
            path: SourcePath::from("silent.src"),
            file: FileId::from(1_u32),
            source: ByteSlice::from(&b"ok"[..]),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Unwanted,
        };
        let visited = reader.visit(
            VisitRequest {
                request,
                needs: RelationNeeds(&[]),
                named: &[],
                project: &project,
            },
            &mut tree,
            &mut symbols,
            &mut |_, _| {},
        );
        assert_eq!(
            visited,
            Err(WalkError::Unsupported),
            "walk returning Ok(()) without invoking FileVisit::visit fails with Unsupported"
        );
    }
}
