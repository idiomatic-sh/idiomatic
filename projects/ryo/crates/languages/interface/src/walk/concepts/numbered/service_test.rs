//! Unit tests for `NumberedWalk` validation, token spelling, and walk error mapping.

use super::service::token_word;
use super::types::NumberedWalk;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::errors::FixedNamesError;
use crate::author::types::{ByteSlice, Bytes, FixedNames, FixedWord, SourcePath};
use crate::connection::concepts::file_visit::interface::FileVisit;
use crate::connection::concepts::file_visit::types::FileFacts;
use crate::connection::concepts::language_connection::interface::WalkEngine as _;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::interface::{Connection as _, Fillers, NoSyntaxRenderer};
use crate::connection::service::ConnectionService;
use crate::connection::types::{
    Coverage, FieldRequest, FileCompleteness, FileRelation, FileRows, FillCompleteness,
    LanguageNaming, NamedRequest, NoteRequest, ProjectUse, Recognition, VisitRequest, WalkRequest,
    WordRequest,
};
use crate::walk::constants::NO_CONFIGURATION;
use crate::walk::interface::{WalkScratch, WalkUseCase};
use instrumentation::Off;
use ryo_operators::TextCarriage;
use ryo_relations::{
    AbsenceCause, Expansions, FileId, NO_SYMBOL, OptionalCapability, Relation, UnknownName,
};
use ryo_table::{Count, NameText, Offset, Position, TableFill};
use ryo_tree::{FileTree, FileTreeWriter, KindBits, NO_FIELD, TreeWrite as _, tree_write};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

macro_rules! stub_walk {
    ($name:ident, fixed: $fixed:expr, outcome: $outcome:expr) => {
        struct $name;

        impl Fillers for $name {
            type File<'f> = ();
            type Renderer = NoSyntaxRenderer;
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
            fn fills_are_complete(_: &()) -> FillCompleteness {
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
            fn recognizes(&self, _: SourcePath<'_>) -> Recognition {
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

#[test]
fn a_parser_failure_propagates_library_error_through_numbered_walk() {
    let walk =
        NumberedWalk::new(SpelledWalk, Off).expect("valid vocabulary constructs NumberedWalk");
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let request = WalkRequest {
        path: SourcePath::from("bad.src"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(&b"bad"[..]),
        fields: FieldRequest::Unwanted,
    };
    let visited = reader.visit(
        VisitRequest {
            request,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        },
        &mut tree,
        &mut symbols,
        &mut |_, _| {},
    );
    assert_eq!(
        visited,
        Err(WalkError::Library),
        "numbered visit propagates WalkError::Library intact instead of erasing it"
    );
    assert_eq!(
        WalkError::Library.to_string(),
        "the parser failed",
        "Library prints its diagnostic message"
    );
}

#[test]
fn a_walk_that_returns_ok_without_calling_visit_is_refused_as_unsupported() {
    let walk =
        NumberedWalk::new(ZeroVisitWalk, Off).expect("valid vocabulary constructs NumberedWalk");
    let mut reader = walk.open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let request = WalkRequest {
        path: SourcePath::from("silent.src"),
        file: FileId::from(1_u32),
        source: ByteSlice::from(&b"ok"[..]),
        fields: FieldRequest::Unwanted,
    };
    let visited = reader.visit(
        VisitRequest {
            request,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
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

#[derive(Default)]
struct TrackingScratch {
    resets: usize,
    buf: Vec<u8>,
}

impl WalkScratch for TrackingScratch {
    fn reset_after_file(&mut self) {
        self.resets += 1_usize;
        self.buf.clear();
        if self.buf.capacity() > 64_usize {
            self.buf.shrink_to(64_usize);
        }
    }
}

struct GatedWalk {
    observed_resets_before_walk: Arc<AtomicUsize>,
    observed_buf_cap_before_walk: Arc<AtomicUsize>,
}

impl Fillers for GatedWalk {
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(crate::no_fillers);
    fn completeness((): &()) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(_: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn fills_are_complete((): &()) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(
        (): &mut (),
        request: NamedRequest<'_, '_>,
        _: &mut [&mut dyn TableFill],
    ) -> Vec<Result<FileRows, WalkError>> {
        request
            .relations
            .iter()
            .map(|_| Err(WalkError::Unsupported))
            .collect()
    }
    fn notes((): &mut (), _: &FileTree, _: ByteSlice<'_>, _: &mut Bytes) {}
    fn spells(_: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }
    fn vocabulary() -> WalkVocabulary {
        WalkVocabulary {
            kinds: WalkKinds(vec![NameText::from("root")]),
            fields: FieldNames(vec![NameText::from("")]),
            fixed: FixedNames(Vec::new()),
        }
    }
}

impl WalkUseCase for GatedWalk {
    type Scratch = TrackingScratch;
    const KIND_COUNT: Count = ryo_table::table::service::count_from_le_bytes(1_usize.to_le_bytes());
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
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if std::path::Path::new(<&str>::from(path))
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("demo"))
        {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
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
        request: WalkRequest<'_>,
        tree: &mut FileTreeWriter<'_>,
        scratch: &mut Self::Scratch,
        visit: &mut impl FileVisit,
    ) -> Result<(), WalkError> {
        self.observed_resets_before_walk
            .store(scratch.resets, Ordering::SeqCst);
        self.observed_buf_cap_before_walk
            .store(scratch.buf.capacity(), Ordering::SeqCst);
        scratch.buf.resize(4096_usize, 1_u8);
        if <&str>::from(request.path) == "fail.demo" {
            return Err(WalkError::Library);
        }
        tree.enter_node(KindBits::from(0_u16), NO_FIELD, Offset::from(0_u32));
        tree.leave_node(Offset::from(1_u32));
        let finished = tree_write::service::finished(tree);
        let mut state = ();
        let mut facts = ConnectionService.file_source::<Self, Off>(&mut state, &Off);
        visit.visit(FileFacts {
            tree: finished,
            source: request.source,
            path: request.path,
            file: request.file,
            facts: &mut facts,
        });
        Ok(())
    }
}

fn test_visit(path: &str, file: u32, naming: LanguageNaming) -> VisitRequest<'_> {
    VisitRequest {
        request: WalkRequest {
            path: SourcePath::from(path),
            file: FileId::from(file),
            source: ByteSlice::from(&b"x"[..]),
            fields: FieldRequest::Unwanted,
        },
        naming,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    }
}

#[test]
fn wrapper_gates_detected_by_recognizes_and_resets_scratch_after_every_file() {
    let kit = instrumentation::recording::Recorder::default();
    let resets_seen = Arc::new(AtomicUsize::new(0_usize));
    let cap_seen = Arc::new(AtomicUsize::new(0_usize));
    let walk = NumberedWalk::new(
        GatedWalk {
            observed_resets_before_walk: Arc::clone(&resets_seen),
            observed_buf_cap_before_walk: Arc::clone(&cap_seen),
        },
        kit.clone(),
    )
    .expect("construct walk");
    let mut reader = walk.open();
    let (mut tree, mut symbols) = (FileTree::default(), Symbols::default());

    let foreign_detected = reader.visit(
        test_visit("foreign.txt", 0_u32, LanguageNaming::Detected),
        &mut tree,
        &mut symbols,
        &mut |_, _| {},
    );
    assert_eq!(
        foreign_detected,
        Err(WalkError::Unsupported),
        "Detected gates unrecognized path in TypedWalkReader::visit"
    );

    let foreign_named = reader.visit(
        test_visit("foreign.txt", 1_u32, LanguageNaming::Named),
        &mut tree,
        &mut symbols,
        &mut |_, _| {},
    );
    assert_eq!(foreign_named, Ok(()), "Named bypasses extension gating");
    assert_eq!(
        resets_seen.load(Ordering::SeqCst),
        0_usize,
        "gate-refused Detected visit does not invoke walk or reset_after_file"
    );

    let failed = reader.visit(
        test_visit("fail.demo", 2_u32, LanguageNaming::Detected),
        &mut tree,
        &mut symbols,
        &mut |_, _| {},
    );
    assert_eq!(
        failed,
        Err(WalkError::Library),
        "WalkError::Library propagates intact"
    );
    assert_eq!(
        resets_seen.load(Ordering::SeqCst),
        1_usize,
        "reset_after_file ran after first Ok walk"
    );
    assert!(
        cap_seen.load(Ordering::SeqCst) <= 64_usize,
        "TrackingScratch shrunk oversized buf back to <= 64 bytes after Ok walk"
    );

    let third = reader.visit(
        test_visit("ok.demo", 3_u32, LanguageNaming::Detected),
        &mut tree,
        &mut symbols,
        &mut |_, _| {},
    );
    assert_eq!(third, Ok(()));
    assert_eq!(
        resets_seen.load(Ordering::SeqCst),
        2_usize,
        "reset_after_file also ran after Err(WalkError::Library) walk"
    );
    assert!(
        cap_seen.load(Ordering::SeqCst) <= 64_usize,
        "TrackingScratch shrunk oversized buf back to <= 64 bytes after Err walk"
    );
    let snapshot = kit.snapshot().expect("every walk closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let recorded = &points["language.walk"];
    assert_eq!(recorded.calls, 4);
    assert_eq!(recorded.counts["elements"], 2);
    assert_eq!(recorded.outcomes["walked"], 2);
    assert_eq!(recorded.outcomes["library"], 1);
    assert_eq!(recorded.outcomes["unsupported"], 1);
    assert_eq!(points["language.walk.clear"].calls, 3);
}
