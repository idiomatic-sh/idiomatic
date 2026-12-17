//! Unit tests for `NumberedWalk` validation and walk error mapping.
use crate::walk::concepts::walk_provider::types::EmptyScratchReader;
use super::schema::NumberedWalk;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, FixedNames, FixedWord, SourcePath};
use crate::author::types_test::author_fixture;
use crate::connection::concepts::file_visit::interface::FileVisitServicePort as ParsedVisitServicePort;
use crate::connection::concepts::file_visit::types::ParsedFile;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::fillers::types::NoSyntaxRenderer;
use crate::connection::concepts::fixed::interface::FixedServicePort as _;
use crate::connection::concepts::language_connection::interface::WalkEngineServicePort as _;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary,
};
use crate::connection::errors::WalkError;

use crate::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::connection::concepts::fillers::interface::{FileNotes, NamedFills};
use crate::connection::concepts::language_connection::interface::NumberedReaderServicePort as NumberedReader;
use crate::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, TypedReaderServicePort as TypedReader,
};
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::types::{
    Coverage, FieldRequest, FileCompleteness, FileRelation, FillCompleteness, LanguageNaming,
    NoteRequest, ProjectUse, Recognition, VisitRequest, WalkRequest, WordRequest,
};
use crate::walk::constants::NO_CONFIGURATION;
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use crate::walk::concepts::walk_provider::interface::WalkServicePort;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{Count, NameText, Offset};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::FieldCode;
use ryo_tree::tree_read::types::KindBits;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Scoped fixture binding for one provider, writer, scratch buffer and visitor.
pub(crate) struct WalkUseCaseImpl<T>(
    /// Dependencies borrowed for this operation.
    T,
);

impl<T> From<T> for WalkUseCaseImpl<T> {
    fn from(parts: T) -> Self {
        Self(parts)
    }
}

macro_rules! stub_walk {
    ($vis:vis $name:ident, fixed: $fixed:expr, outcome: $outcome:expr) => {
        $vis struct $name;

        impl Fillers for $name {
            type Instruments = Off;
            fn instruments(&self) -> &Self::Instruments { &Off }
            type File<'f> = ();
            type Renderer = NoSyntaxRenderer;
            ryo_relations::each_relation!(crate::no_fillers);
            fn completeness(&self,_: &()) -> FileCompleteness {
                FileCompleteness {
                    syntax: SyntaxCompleteness::Complete,
                    lexical: SyntaxCompleteness::Complete,
                }
            }
            fn coverage(&self, _: Relation) -> Coverage {
                Coverage::Absent(AbsenceCause::NoSuchConstruct)
            }
            fn fills_are_complete(&self,_: &()) -> FillCompleteness {
                FillCompleteness::Complete
            }
            fn named<Sink>(&self) -> crate::connection::concepts::fillers::interface::NamedFills<Self, Sink>
            where
                Sink: ryo_table::table_fill::interface::TableFillServicePort + ?Sized,
            {
                crate::connection::concepts::fillers::interface::NamedFills::Unsupported
            }
            fn notes(&self) -> crate::connection::concepts::fillers::interface::FileNotes<Self> {
                crate::connection::concepts::fillers::interface::FileNotes::Absent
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

        impl WalkProviderServicePort for $name {
            type UseCase<'a, Tree: ryo_tree::tree_read::interface::TreeReadServicePort, V: ParsedVisitServicePort<Self> + 'a> = WalkUseCaseImpl<(
                &'a Self,
                &'a mut Tree,
                &'a mut Self::Scratch,
                &'a mut V,
            )>;

            type Scratch = EmptyScratchReader;
            const KIND_COUNT: Count =
                ryo_table::table::types::Count(4_usize);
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
        }

        impl<Tree: ryo_tree::tree_read::interface::TreeReadServicePort,V: ParsedVisitServicePort<$name>> WalkServicePort
            for WalkUseCaseImpl<(&$name, &mut Tree, &mut EmptyScratchReader, &mut V)>
        {
            fn walk(&mut self, _: WalkRequest<'_>) -> Result<(), WalkError> {
                $outcome
            }
        }
    };
}

stub_walk!(pub(crate) SpelledWalk, fixed: vec![NameText::from("alpha")], outcome: Err(WalkError::Library));
stub_walk!(
    pub(in crate::walk) DuplicateFixedWalk,
    fixed: vec![NameText::from("alpha"), NameText::from("beta"), NameText::from("alpha")],
    outcome: Err(WalkError::Unsupported)
);
stub_walk!(
    pub(in crate::walk) EmptyFixedWalk,
    fixed: vec![NameText::from("alpha"), NameText::from("")],
    outcome: Err(WalkError::Unsupported)
);
stub_walk!(
    ZeroVisitWalk,
    fixed: vec![NameText::from("alpha")],
    outcome: Ok(())
);

#[test]
fn a_parser_failure_propagates_library_error_through_numbered_walk() {
    let walk = NumberedWalk::try_from((
        || SpelledWalk,
        crate::author::types_test::fixture_symbols::new(Off),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    ))
    .expect("valid vocabulary constructs NumberedWalk");
    let mut reader = walk.open();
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
    let walk = NumberedWalk::try_from((
        || ZeroVisitWalk,
        crate::author::types_test::fixture_symbols::new(Off),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    ))
    .expect("valid vocabulary constructs NumberedWalk");
    let mut reader = walk.open();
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
        &mut symbols,
        &mut |_, _| {},
    );
    assert_eq!(
        visited,
        Err(WalkError::Unsupported),
        "walk returning Ok(()) without invoking ParsedVisitServicePort::visit fails with Unsupported"
    );
}

#[derive(Default)]
struct TrackingScratch {
    resets: usize,
    buf: Vec<u8>,
}

impl WalkScratchServicePort for TrackingScratch {
    fn reset_after_file(&mut self) {
        self.resets += 1_usize;
        self.buf.clear();
        if self.buf.capacity() > 64_usize {
            self.buf.shrink_to(64_usize);
        }
    }
}

/// Keep the original recognition-only fixture separate from the two metadata configurations.
#[derive(Clone, Copy)]
enum Metadata {
    RecognitionOnly,
    Deferred,
    Words,
}

struct GatedWalk {
    recorder: Recorder,
    metadata: Metadata,
    configuration: ParseConfigurationIdentity<'static>,
    vocabulary_reads: AtomicUsize,
    observed_resets_before_walk: Arc<AtomicUsize>,
    observed_buf_cap_before_walk: Arc<AtomicUsize>,
}

impl GatedWalk {
    fn recorded(kit: &Recorder, metadata: Metadata) -> Self {
        Self {
            recorder: kit.clone(),
            metadata,
            configuration: NO_CONFIGURATION,
            vocabulary_reads: AtomicUsize::default(),
            observed_resets_before_walk: Arc::default(),
            observed_buf_cap_before_walk: Arc::default(),
        }
    }
}

impl Fillers for GatedWalk {
    type Instruments = Recorder;
    fn instruments(&self) -> &Self::Instruments {
        &self.recorder
    }
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(crate::no_fillers);
    fn completeness(&self,(): &()) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(&self, _: Relation) -> Coverage {
        match self.metadata {
            Metadata::RecognitionOnly => Coverage::Absent(AbsenceCause::NoSuchConstruct),
            Metadata::Deferred => Coverage::Absent(AbsenceCause::NotYetRead),
            Metadata::Words => Coverage::Answers,
        }
    }
    fn fills_are_complete(&self,(): &()) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named<Sink>(&self) -> NamedFills<Self, Sink>
    where
        Sink: TableFill + ?Sized,
    {
        NamedFills::Unsupported
    }
    fn notes(&self) -> FileNotes<Self> {
        FileNotes::Absent
    }
    fn spells(&self, _: KindBits) -> TextCarriage {
        if matches!(self.metadata, Metadata::Words) {
            TextCarriage::Carries
        } else {
            TextCarriage::Omitted
        }
    }
    fn vocabulary(&self) -> WalkVocabulary {
        let _prior = self.vocabulary_reads.fetch_add(1, Ordering::SeqCst);
        let kind = NameText::from(if matches!(self.metadata, Metadata::Words) {
            "word"
        } else {
            "root"
        });
        WalkVocabulary {
            kinds: WalkKinds(vec![kind]),
            fields: FieldNames(vec![NameText::from("")]),
            fixed: FixedNames(match self.metadata {
                Metadata::RecognitionOnly => Vec::new(),
                Metadata::Deferred | Metadata::Words => vec![kind],
            }),
        }
    }
}

impl WalkProviderServicePort for GatedWalk {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = TrackingScratch;
    const KIND_COUNT: Count = Count(1_usize);
    fn capabilities(&self) -> &'static [OptionalCapability] {
        &[]
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        self.configuration
    }
    fn includes_expansions(&self, _: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if Path::new(<&str>::from(path))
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
}

impl<Tree: TreeRead, V: ParsedVisitServicePort<GatedWalk>> WalkServicePort
    for WalkUseCaseImpl<(&GatedWalk, &mut Tree, &mut TrackingScratch, &mut V)>
{
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError> {
        let (provider, tree, scratch, visit) = &mut self.0;
        provider
            .observed_resets_before_walk
            .store(scratch.resets, Ordering::SeqCst);
        provider
            .observed_buf_cap_before_walk
            .store(scratch.buf.capacity(), Ordering::SeqCst);
        scratch.buf.resize(4096_usize, 1_u8);
        if <&str>::from(request.path) == "fail.demo" {
            return Err(WalkError::Library);
        }
        tree.enter_node(
            KindBits::from(0_u16),
            FieldCode::NO_FIELD,
            Offset::from(0_u32),
        );
        tree.leave_node(Offset::from(1_u32));
        let finished = tree.finished().as_ref();
        let mut state = ();
        visit.visit(ParsedFile {
            tree: finished,
            request,
            model: &mut state,
        });
        if <&str>::from(request.path) == "duplicate.demo" {
            visit.visit(ParsedFile {
                tree: finished,
                request,
                model: &mut state,
            });
        }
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

/// Exercise the same direct handoff from the registry that the CLI and SDK use.
#[derive(Default)]
struct ForwardedVisits(usize);

impl NumberedConsumer for ForwardedVisits {
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, _: &mut Symbols)
    where
        F: FactSource + ?Sized + 'file,
    {
        assert_eq!(file.facts.completeness(), file.completeness);
        self.0 += 1;
    }
}

#[test]
fn rejects_duplicate_visit_and_reuses_the_reader() {
    let kit = Recorder::default();
    let chosen = kit.clone();
    let resets = Arc::new(AtomicUsize::new(usize::MAX));
    let seen = Arc::clone(&resets);
    let walk = NumberedWalk::try_from((
        move || GatedWalk {
            observed_resets_before_walk: Arc::clone(&seen),
            ..GatedWalk::recorded(&chosen, Metadata::Words)
        },
        crate::author::types_test::fixture_symbols::new(kit.clone()),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    ))
    .expect("register");
    let mut reader = walk.open_typed();
    let mut symbols = Symbols::default();
    for (path, file, expected) in [
        ("duplicate.demo", 1, Err(WalkError::Unsupported)),
        ("ok.demo", 2, Ok(())),
    ] {
        let mut consumed = ForwardedVisits::default();
        let result = NumberedReader::visit(
            &mut reader,
            test_visit(path, file, LanguageNaming::Detected),
            &mut symbols,
            &mut |numbered, table| consumed.consume(numbered, table),
        );
        assert_eq!(result, expected);
        assert_eq!(reader.tree.kind_codes(), &[KindBits::from(0_u16)]);
        reader.release_tree();
        assert_eq!(reader.tree.kind_codes(), &[]);
        assert_eq!(consumed.0, 1, "never publish a second model for one file");
    }
    assert_eq!(
        resets.load(Ordering::SeqCst),
        1,
        "reset after the duplicate"
    );
    let snapshot = kit.snapshot().expect("both measurements closed");
    let point = &snapshot.threads[&std::thread::current().id()].points["language.walk"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.outcomes["unsupported"], 1);
    assert_eq!(point.outcomes["walked"], 1);

    let mut direct = ForwardedVisits::default();
    let mut typed = walk.open_typed();
    TypedReader::visit(
        &mut typed,
        test_visit("ok.demo", 3, LanguageNaming::Detected),
        &mut symbols,
        &mut direct,
    )
    .expect("the same consumer accepts a concrete source");
    assert_eq!(direct.0, 1);
    assert_eq!(typed.tree.kind_codes(), &[]);
    let duplicate = test_visit("duplicate.demo", 4, LanguageNaming::Detected);
    let result = TypedReader::visit(&mut typed, duplicate, &mut symbols, &mut direct);
    assert_eq!(result, Err(WalkError::Unsupported));
    assert_eq!(direct.0, 2);
    assert_eq!(typed.tree.kind_codes(), &[]);
}

#[test]
fn each_open_owns_one_worker_and_reuses_it_across_files() {
    let kit = Recorder::default();
    let chosen = kit.clone();
    let created = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&created);
    let resets = [(); 3].map(|()| Arc::new(AtomicUsize::new(usize::MAX)));
    let seen = resets.clone();
    let walk = NumberedWalk::try_from((
        move || {
            let slot = count.fetch_add(1, Ordering::SeqCst);
            GatedWalk {
                observed_resets_before_walk: Arc::clone(&seen[slot]),
                ..GatedWalk::recorded(&chosen, Metadata::Words)
            }
        },
        crate::author::types_test::fixture_symbols::new(kit.clone()),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    ))
    .expect("register");
    assert_eq!(created.load(Ordering::SeqCst), 1, "one metadata instance");
    let mut first = walk.open();
    let mut second = walk.open();
    let mut symbols = Symbols::default();
    for (reader, path, expected) in [
        (&mut first, "fail.demo", Err(WalkError::Library)),
        (&mut second, "ok.demo", Ok(())),
    ] {
        assert_eq!(
            reader.visit(
                test_visit(path, 1, LanguageNaming::Detected),
                &mut symbols,
                &mut |_, _| {}
            ),
            expected,
        );
    }
    first
        .visit(
            test_visit("ok.demo", 2, LanguageNaming::Detected),
            &mut symbols,
            &mut |_, _| {},
        )
        .expect("retry after failure");
    assert_eq!(created.load(Ordering::SeqCst), 3);
    assert_eq!(
        resets.map(|counter| counter.load(Ordering::SeqCst)),
        [usize::MAX, 1, 0]
    );
}

#[test]
fn changed_worker_vocabulary_or_configuration_cannot_reach_a_file() {
    for (metadata, configuration) in [
        (Metadata::Words, NO_CONFIGURATION),
        (
            Metadata::Deferred,
            ParseConfigurationIdentity::from("changed"),
        ),
    ] {
        let kit = Recorder::default();
        let chosen = kit.clone();
        let calls = AtomicUsize::new(0);
        let observed = Arc::new(AtomicUsize::new(usize::MAX));
        let parsed = Arc::clone(&observed);
        let walk = NumberedWalk::try_from((
            move || {
                let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
                GatedWalk {
                    configuration: if first {
                        NO_CONFIGURATION
                    } else {
                        configuration
                    },
                    observed_resets_before_walk: Arc::clone(&parsed),
                    ..GatedWalk::recorded(
                        &chosen,
                        if first { Metadata::Deferred } else { metadata },
                    )
                }
            },
            crate::author::types_test::fixture_symbols::new(kit.clone()),
            || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
            kit.clone(),
            crate::author::types_test::fixture_trees::new(kit.clone()),
        ))
        .expect("initial metadata valid");
        assert!(matches!(walk.try_worker(), Err(WalkError::WorkerMismatch)));
        let mut reader = walk.open();
        for naming in [LanguageNaming::Detected, LanguageNaming::Named] {
            assert_eq!(
                reader.visit(
                    test_visit("ok.demo", 1, naming),
                    &mut Symbols::default(),
                    &mut |_, _| panic!("incompatible worker lent a file")
                ),
                Err(WalkError::WorkerMismatch)
            );
        }
        assert_eq!(observed.load(Ordering::SeqCst), usize::MAX);
    }
}

#[test]
fn explicit_vocabulary_reads_still_execute_the_registered_provider() {
    let kit = Recorder::default();
    let chosen = kit.clone();
    let walk = NumberedWalk::try_from((
        move || GatedWalk::recorded(&chosen, Metadata::Words),
        crate::author::types_test::fixture_symbols::new(kit.clone()),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    ))
    .expect("register");
    let _reader = walk.open_typed();
    assert_eq!(walk.walk.vocabulary_reads.load(Ordering::SeqCst), 1);
    for calls in [2_usize, 3] {
        assert_eq!(walk.vocabulary().kinds.0, [NameText::from("word")]);
        assert_eq!(walk.walk.vocabulary_reads.load(Ordering::SeqCst), calls);
    }
}

#[test]
fn numbered_metadata_belongs_to_the_selected_walk_instance() {
    let make = |metadata| {
        let kit = Recorder::default();
        let chosen = kit.clone();
        NumberedWalk::try_from((
            move || GatedWalk::recorded(&chosen, metadata),
            crate::author::types_test::fixture_symbols::new(kit.clone()),
            || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
            kit.clone(),
            crate::author::types_test::fixture_trees::new(kit.clone()),
        ))
        .expect("construct walk")
    };
    let plain = make(Metadata::Deferred);
    let words = make(Metadata::Words);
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
        let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
        let mut reader = walk.open();
        let mut visit = test_visit("ok.demo", 0_u32, LanguageNaming::Detected);
        visit.words = WordRequest::Wanted;
        let mut visited = false;
        reader
            .visit(visit, &mut Symbols::default(), &mut |file, _| {
                visited = true;
                assert_eq!(file.words.len(), 1);
                assert_eq!(
                    file.words.first() != Some(&ryo_relations::terms::types::Symbol::NO_SYMBOL),
                    carries
                );
                let fixed =
                    dictionaries.intern(file.fact_words, TextBytes::from(expected.as_slice()));
                assert_eq!(
                    fixed,
                    crate::connection::concepts::fixed::factory::new(instrumentation::Off)
                        .fixed(&walk.vocabulary().fixed, FixedWord::from(0_u32))
                );
            })
            .expect("visit configured walk");
        assert!(visited);
    }
}

#[test]
fn wrapper_gates_detected_by_recognizes_and_resets_scratch_after_every_file() {
    let kit = Recorder::default();
    let chosen = kit.clone();
    let resets_seen = Arc::new(AtomicUsize::new(0_usize));
    let cap_seen = Arc::new(AtomicUsize::new(0_usize));
    let resets = Arc::clone(&resets_seen);
    let capacity = Arc::clone(&cap_seen);
    let walk = NumberedWalk::try_from((
        move || GatedWalk {
            observed_resets_before_walk: Arc::clone(&resets),
            observed_buf_cap_before_walk: Arc::clone(&capacity),
            ..GatedWalk::recorded(&chosen, Metadata::RecognitionOnly)
        },
        crate::author::types_test::fixture_symbols::new(kit.clone()),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    ))
    .expect("construct walk");
    let mut reader = walk.open();
    let mut symbols = Symbols::default();

    let foreign_detected = reader.visit(
        test_visit("foreign.txt", 0_u32, LanguageNaming::Detected),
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
