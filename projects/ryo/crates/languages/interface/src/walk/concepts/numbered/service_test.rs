//! Unit tests for `NumberedWalk` validation, token spelling, and walk error mapping.

use crate::DictionaryFactory;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::errors::FixedNamesError;
use crate::author::types::{ByteSlice, FixedNames, FixedWord, SourcePath};
use crate::composition::NumberedWalk;
use crate::connection::concepts::file_visit::interface::ParsedVisit;
use crate::connection::concepts::file_visit::types::ParsedFile;
use crate::connection::concepts::language_connection::interface::WalkEngine as _;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::token_source::interface::TokenSource as _;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::interface::{Connection as _, Fillers, NoSyntaxRenderer};
use crate::connection::service::ConnectionService;
use crate::connection::types::{
    Coverage, FieldRequest, FileCompleteness, FileRelation, FillCompleteness, LanguageNaming,
    NoteRequest, ProjectUse, Recognition, VisitRequest, WalkRequest, WordRequest,
};
use crate::walk::constants::NO_CONFIGURATION;
use crate::walk::interface::{WalkScratch, WalkUseCase};
use crate::{FileTreeFactory, FileTrees as _};
use instrumentation::Off;
use ryo_operators::TextCarriage;
use ryo_relations::{AbsenceCause, Expansions, FileId, OptionalCapability, Relation, UnknownName};
use ryo_table::{Count, NameText, Offset};
use ryo_tree::{FileTreeWriter, KindBits, NO_FIELD, TreeWrite as _, tree_write};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

macro_rules! stub_walk {
    ($name:ident, fixed: $fixed:expr, outcome: $outcome:expr) => {
        struct $name;

        impl Fillers for $name {
            type Instruments = Off;
            type File<'f> = ();
            type Renderer = NoSyntaxRenderer;
            fn renderer(&self) -> &Self::Renderer {
                &NoSyntaxRenderer
            }
            ryo_relations::each_relation!(crate::no_fillers);
            fn completeness(&self, _: &()) -> FileCompleteness {
                FileCompleteness {
                    syntax: SyntaxCompleteness::Complete,
                    lexical: SyntaxCompleteness::Complete,
                }
            }
            fn coverage(&self, _: Relation) -> Coverage {
                Coverage::Absent(AbsenceCause::NoSuchConstruct)
            }
            fn fills_are_complete(&self, _: &()) -> FillCompleteness {
                FillCompleteness::Complete
            }
            fn named<Sink>(&self) -> crate::NamedFills<Self, Sink>
            where
                Sink: crate::TableFill + ?Sized,
            {
                crate::NamedFills::Unsupported
            }
            fn notes(&self) -> crate::FileNotes<Self> {
                crate::FileNotes::Absent
            }
            fn spells(&self, kind: KindBits) -> TextCarriage {
                if u16::from(kind) == 2_u16 {
                    TextCarriage::Carries
                } else {
                    TextCarriage::Omitted
                }
            }
            fn vocabulary(&self) -> WalkVocabulary {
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
            fn reset_after_file(&self, scratch: &mut Self::Scratch) {
                scratch.reset_after_file();
            }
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
                _: &mut FileTreeWriter<'_, Off>,
                _: &mut (),
                _: &mut impl ParsedVisit<Self>,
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
    use crate::author::concepts::symbol_table::{
        interface::SymbolTable as _, service::SymbolTableService, types::SymbolText,
    };
    let mut tree = FileTreeFactory::new(Off).empty();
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
    let walk = NumberedWalk::from_walk(SpelledWalk, DictionaryFactory::new(Off), Off)
        .expect("valid vocabulary");
    let mut symbols = Symbols::default();
    let mut words = Vec::new();
    walk.collect(finished, source, &mut symbols, &mut words);
    assert_eq!(
        words[1],
        ryo_relations::NO_SYMBOL,
        "node with children has no text"
    );
    for at in [2_usize, 3_usize] {
        assert_eq!(
            SymbolTableService.text_of(&symbols, source, words[at]),
            SymbolText::Text(NameText::from("one")),
            "childless nodes and tokens carry their spelling"
        );
    }
}

#[test]
fn a_language_whose_fixed_names_repeat_is_refused_at_link() {
    let result = NumberedWalk::from_walk(DuplicateFixedWalk, DictionaryFactory::new(Off), Off);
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
    let result = NumberedWalk::from_walk(DuplicateFixedWalk, DictionaryFactory::new(Off), Off);
    assert_eq!(
        result.err().map(|error| error.to_string()),
        Some("the fixed name at place 2 is stated before, at place 0".to_owned()),
        "duplicate fixed name prints build 139 error text"
    );
}

#[test]
fn an_empty_fixed_name_is_refused_at_link() {
    let result = NumberedWalk::from_walk(EmptyFixedWalk, DictionaryFactory::new(Off), Off);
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
    let walk = NumberedWalk::from_walk(SpelledWalk, DictionaryFactory::new(Off), Off)
        .expect("valid vocabulary constructs NumberedWalk");
    let mut reader = walk.open();
    let mut tree = FileTreeFactory::new(Off).empty();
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
    let walk = NumberedWalk::from_walk(ZeroVisitWalk, DictionaryFactory::new(Off), Off)
        .expect("valid vocabulary constructs NumberedWalk");
    let mut reader = walk.open();
    let mut tree = FileTreeFactory::new(Off).empty();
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
        "walk returning Ok(()) without invoking ParsedVisit::visit fails with Unsupported"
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

use instrumentation::recording::Recorder;
struct GatedWalk {
    reads_words: bool,
    observed_resets_before_walk: Arc<AtomicUsize>,
    observed_buf_cap_before_walk: Arc<AtomicUsize>,
}

impl Fillers for GatedWalk {
    type Instruments = Recorder;
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;
    fn renderer(&self) -> &Self::Renderer {
        &NoSyntaxRenderer
    }
    ryo_relations::each_relation!(crate::no_fillers);
    fn completeness(&self, (): &()) -> FileCompleteness {
        FileCompleteness {
            syntax: if self.reads_words {
                SyntaxCompleteness::Complete
            } else {
                SyntaxCompleteness::Incomplete
            },
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(&self, _: Relation) -> Coverage {
        if self.reads_words {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NotYetRead)
        }
    }
    fn fills_are_complete(&self, (): &()) -> FillCompleteness {
        if self.reads_words {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    }
    fn named<Sink>(&self) -> crate::NamedFills<Self, Sink>
    where
        Sink: crate::TableFill + ?Sized,
    {
        if self.reads_words {
            crate::NamedFills::Provider(|(), request, _| {
                vec![Ok(crate::FileRows::Complete); request.relations.len()]
            })
        } else {
            crate::NamedFills::Unsupported
        }
    }
    fn notes(&self) -> crate::FileNotes<Self> {
        if self.reads_words {
            crate::FileNotes::FromFile(|(), out| out.as_mut_vec().push(1))
        } else {
            crate::FileNotes::Absent
        }
    }
    fn spells(&self, _: KindBits) -> TextCarriage {
        if self.reads_words {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            kinds: WalkKinds(vec![NameText::from(if self.reads_words {
                "word"
            } else {
                "root"
            })]),
            fields: FieldNames(vec![NameText::from("")]),
            fixed: FixedNames(vec![NameText::from(if self.reads_words {
                "word"
            } else {
                "root"
            })]),
        }
    }
}

impl WalkUseCase for GatedWalk {
    type Scratch = TrackingScratch;
    fn reset_after_file(&self, scratch: &mut Self::Scratch) {
        scratch.reset_after_file();
    }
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
        tree: &mut FileTreeWriter<'_, Recorder>,
        scratch: &mut Self::Scratch,
        visit: &mut impl ParsedVisit<Self>,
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
        visit.visit(ParsedFile {
            tree: finished,
            source: request.source,
            path: request.path,
            file: request.file,
            state: &mut state,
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

fn assert_selected_fact_routes(
    walk: &GatedWalk,
    file: &mut crate::NumberedFile<'_, Recorder>,
    carries: bool,
) {
    use crate::{FactSource as _, FileSources as _};
    let schema = FileRelation {
        name: ryo_relations::catalog::service::name_ref_literal(b"probe"),
        columns: &[],
    };
    let result = file.facts.named(
        crate::NamedRequest {
            relations: &[&schema],
            words: file.named_words,
        },
        &mut [],
    );
    let direct_kit = Recorder::default();
    let direct = crate::WalkFiles::new(walk, &direct_kit);
    let mut state = ();
    let mut source = direct.file_source(&mut state);
    let mut notes = crate::Bytes::default();
    source.notes(file.tree, ByteSlice::from(&b"x"[..]), &mut notes);
    assert_eq!(&notes, file.notes);
    assert_eq!(source.completeness(), file.completeness);
    assert_eq!(source.fills_are_complete(), file.facts.fills_are_complete());
    assert_eq!(
        source.named(
            crate::NamedRequest {
                relations: &[&schema],
                words: file.named_words
            },
            &mut []
        ),
        result
    );
    assert_eq!(
        result,
        if carries {
            vec![Ok(crate::FileRows::Complete)]
        } else {
            vec![Err(WalkError::Unsupported)]
        }
    );
    assert_eq!(
        file.facts.fills_are_complete(),
        if carries {
            FillCompleteness::Complete
        } else {
            FillCompleteness::Incomplete
        }
    );
}

#[test]
fn numbered_metadata_belongs_to_the_selected_walk_instance() {
    let make = |reads_words| {
        let kit = Recorder::default();
        NumberedWalk::from_walk(
            GatedWalk {
                reads_words,
                observed_resets_before_walk: Arc::default(),
                observed_buf_cap_before_walk: Arc::default(),
            },
            DictionaryFactory::new(kit.clone()),
            kit,
        )
        .expect("construct walk")
    };
    let plain = make(false);
    let words = make(true);
    let kind = KindBits::from(0_u16);
    assert_eq!(
        plain.coverage(Relation::TokenLink),
        Coverage::Absent(AbsenceCause::NotYetRead)
    );
    assert_eq!(words.coverage(Relation::TokenLink), Coverage::Answers);
    assert_eq!(plain.spells(kind), TextCarriage::Omitted);
    assert_eq!(words.spells(kind), TextCarriage::Carries);
    assert_eq!(plain.vocabulary().kinds.0, [NameText::from("root")]);
    assert_eq!(words.vocabulary().kinds.0, [NameText::from("word")]);
    assert!(
        !plain
            .capabilities()
            .contains(&OptionalCapability::DocumentLink)
    );
    assert!(
        words
            .capabilities()
            .contains(&OptionalCapability::DocumentLink)
    );

    for (walk, expected, carries) in [(&plain, b"root", false), (&words, b"word", true)] {
        use crate::{Intern as _, TextBytes};
        let mut reader = walk.open();
        let mut visit = test_visit("ok.demo", 0_u32, LanguageNaming::Detected);
        visit.words = WordRequest::Wanted;
        visit.notes = NoteRequest::Wanted;
        let mut tree = FileTreeFactory::new(Recorder::default()).empty();
        let mut visited = false;
        reader
            .visit(
                visit,
                &mut tree,
                &mut Symbols::default(),
                &mut |mut file, _| {
                    visited = true;
                    assert_eq!(
                        file.completeness.syntax == SyntaxCompleteness::Complete,
                        carries
                    );
                    assert_eq!(
                        <&[u8]>::from(file.notes.as_slice()),
                        if carries { &[1_u8][..] } else { &[][..] }
                    );
                    assert_selected_fact_routes(&walk.walk, &mut file, carries);
                    assert_eq!(file.words.len(), 1);
                    assert_eq!(file.words.first() != Some(&crate::NO_SYMBOL), carries);
                    let fixed = file.fact_words.intern(TextBytes::from(expected.as_slice()));
                    assert_eq!(
                        fixed,
                        ConnectionService.fixed(&walk.vocabulary().fixed, FixedWord::from(0_u32))
                    );
                },
            )
            .expect("visit configured walk");
        assert!(visited);
        let log = walk.instruments.snapshot().expect("visit closed");
        let points = &log.threads[&std::thread::current().id()].points;
        assert_eq!(points["language.named"].calls, 1);
        assert_eq!(points["language.walk"].calls, 1);
    }
}

#[test]
fn wrapper_gates_detected_by_recognizes_and_resets_scratch_after_every_file() {
    let kit = Recorder::default();
    let resets_seen = Arc::new(AtomicUsize::new(0_usize));
    let cap_seen = Arc::new(AtomicUsize::new(0_usize));
    let walk = NumberedWalk::from_walk(
        GatedWalk {
            reads_words: false,
            observed_resets_before_walk: Arc::clone(&resets_seen),
            observed_buf_cap_before_walk: Arc::clone(&cap_seen),
        },
        DictionaryFactory::new(kit.clone()),
        kit.clone(),
    )
    .expect("construct walk");
    let mut reader = walk.open();
    let (mut tree, mut symbols) = (
        FileTreeFactory::new(kit.clone()).empty(),
        Symbols::default(),
    );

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

/// A token worker that leaves an unmistakable symbol for every spelling it receives.
struct SelectedTokens(Arc<AtomicUsize>);

impl crate::author::concepts::token_words::interface::TokenWords for SelectedTokens {
    fn collect_words<'s>(
        &self,
        _symbols: &mut Symbols,
        source: ByteSlice<'_>,
        spellings: impl ExactSizeIterator<
            Item = crate::author::concepts::symbol_table::types::SymbolText<'s>,
        >,
        words: &mut Vec<ryo_relations::Symbol>,
    ) {
        assert_eq!(<&[u8]>::from(source), b"x");
        assert_eq!(
            spellings.collect::<Vec<_>>(),
            [crate::author::concepts::symbol_table::types::SymbolText::Text(NameText::from("x"))]
        );
        let _previous = self.0.fetch_add(1_usize, Ordering::SeqCst);
        words.clear();
        words.push(ryo_relations::Symbol::from(73_u32));
    }
}

#[test]
fn registered_reader_runs_the_selected_token_worker_only_when_words_are_wanted() {
    use super::service::NumberedWalkService;
    use super::types::NumberedPorts;
    use crate::connection::concepts::filler_writer::service::ColumnFillService;
    use crate::connection::concepts::language_connection::service::LanguageConnectionService;
    let kit = Recorder::default();
    let calls = Arc::<AtomicUsize>::default();
    let walk = NumberedWalkService::new(
        GatedWalk {
            reads_words: true,
            observed_resets_before_walk: Arc::default(),
            observed_buf_cap_before_walk: Arc::default(),
        },
        DictionaryFactory::new(kit.clone()),
        kit.clone(),
        NumberedPorts {
            catalog: ryo_relations::CatalogService,
            description: ryo_relations::DescriptionService,
            tokens: SelectedTokens(Arc::clone(&calls)),
            columns: ColumnFillService::new(kit.clone()),
            connections: LanguageConnectionService::new(kit.clone()),
        },
    )
    .expect("checked walk");
    let mut reader = walk.open();
    let mut tree = FileTreeFactory::new(kit).empty();
    let mut symbols = Symbols::default();
    let mut outputs = Vec::new();
    for demand in [
        WordRequest::Wanted,
        WordRequest::Unwanted,
        WordRequest::Wanted,
    ] {
        let mut visit = test_visit("ok.demo", 0_u32, LanguageNaming::Detected);
        visit.words = demand;
        reader
            .visit(visit, &mut tree, &mut symbols, &mut |file, _| {
                outputs.push(file.words.to_vec());
            })
            .expect("visit");
    }
    let marker = ryo_relations::Symbol::from(73_u32);
    assert_eq!(outputs, [vec![marker], vec![], vec![marker]]);
    assert_eq!(calls.load(Ordering::SeqCst), 2_usize);
}
