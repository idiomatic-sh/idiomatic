//! Unit tests for `NumberedWalk` validation and walk error mapping.
use super::interface::NumberedServicePort;
use super::schema::{CheckedVocabulary, ReaderParts};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::errors::FixedNamesError;
use crate::author::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, FixedNames, FixedWord, SourcePath};
use crate::author::types_test::author_fixture;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::fillers::types::NoSyntaxRenderer;
use crate::connection::concepts::fixed::interface::FixedServicePort as _;
use crate::connection::concepts::parsed_file_visit::interface::{
    ParsedFileVisitServicePort, ParsedVisitServicePort,
};
use crate::connection::concepts::parsed_file_visit::types::NumberedVisitState;
use crate::connection::concepts::parsed_file_visit::types::ParsedFile;
use crate::connection::concepts::points::types::LanguageOutcome;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, VisitServicePort as _,
};
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use crate::connection::concepts::{facts, filler_writer, parsed_file_visit};
use crate::connection::errors::WalkError;
use crate::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use crate::walk::concepts::walk_provider::types::EmptyScratchReader;
use core::fmt::Debug;
use instrumentation::Instruments;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::trees::interface::TreesServicePort;
use std::panic::AssertUnwindSafe;

use crate::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::connection::concepts::fillers::interface::{FileNotes, NamedFills};
use crate::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, TypedReaderServicePort as TypedReader,
};
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use crate::connection::types::{
    Coverage, FieldRequest, FileCompleteness, FileRelation, FillCompleteness, FillDemand,
    LanguageNaming, NoteRequest, ProjectUse, Recognition, VisitRequest, WalkRequest, WordRequest,
};
use crate::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use crate::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use crate::walk::concepts::walk_provider::interface::WalkServicePort;
use crate::walk::constants::NO_CONFIGURATION;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::rows::types::TextCarriage;
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_symbols::intern::interface::InternServicePort;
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
                    grammar: Vec::new(),
                    roots: Vec::new(),
                    node_kinds: 0_usize.into(),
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
            fn parser_scratch(&self) -> Self::Scratch {
                EmptyScratchReader
            }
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
            fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
                for (_, slot) in texts.iter().zip(out) {
                    *slot = WordForm::NotIdentifier;
                }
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
    let walk = numbered(
        || SpelledWalk,
        crate::author::types_test::fixture_symbols::new(Off),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    )
    .expect("valid vocabulary constructs NumberedWalk");
    let mut reader = walk.open();
    let mut symbols = Symbols::default();
    let request = WalkRequest {
        path: SourcePath::from("bad.src"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(&b"bad"[..]),
        fields: FieldRequest::Unwanted,
        fills: FillDemand::Unwanted,
    };
    let visited = observe(
        &mut reader,
        VisitRequest {
            request,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        },
        &mut symbols,
        |_, _| {},
    );
    assert_eq!(
        visited,
        Err(WalkError::Library),
        "numbered visit propagates WalkError::Library intact instead of erasing it"
    );
    assert_ne!(
        LanguageOutcome::from(WalkError::Rejected),
        LanguageOutcome::from(WalkError::Library)
    );
    assert_eq!(
        WalkError::Library.to_string(),
        "the parser failed",
        "Library prints its diagnostic message"
    );
}

#[test]
fn a_walk_that_returns_ok_without_calling_visit_is_refused_as_unsupported() {
    let walk = numbered(
        || ZeroVisitWalk,
        crate::author::types_test::fixture_symbols::new(Off),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    )
    .expect("valid vocabulary constructs NumberedWalk");
    let mut reader = walk.open();
    let mut symbols = Symbols::default();
    let request = WalkRequest {
        path: SourcePath::from("silent.src"),
        file: FileId::from(1_u32),
        source: ByteSlice::from(&b"ok"[..]),
        fields: FieldRequest::Unwanted,
        fills: FillDemand::Unwanted,
    };
    let visited = observe(
        &mut reader,
        VisitRequest {
            request,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        },
        &mut symbols,
        |_, _| {},
    );
    assert_eq!(
        visited,
        Err(WalkError::Unsupported),
        "walk returning Ok(()) without invoking ParsedVisitServicePort::visit fails with Unsupported"
    );
}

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
    vocabulary_reads: Arc<AtomicUsize>,
    scratch_created: Arc<AtomicUsize>,
    observed_resets_before_walk: Arc<AtomicUsize>,
    observed_buf_cap_before_walk: Arc<AtomicUsize>,
}

impl GatedWalk {
    fn recorded(kit: &Recorder, metadata: Metadata) -> Self {
        Self {
            recorder: kit.clone(),
            metadata,
            configuration: NO_CONFIGURATION,
            vocabulary_reads: Arc::default(),
            scratch_created: Arc::default(),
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
    fn completeness(&self, (): &()) -> FileCompleteness {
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
    fn fills_are_complete(&self, (): &()) -> FillCompleteness {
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
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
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
    fn parser_scratch(&self) -> Self::Scratch {
        let _previous = self.scratch_created.fetch_add(1, Ordering::SeqCst);
        TrackingScratch {
            resets: 0,
            buf: Vec::new(),
        }
    }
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
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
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
        assert_ne!(
            <&str>::from(request.path),
            "panic.demo",
            "parser panic after delivery"
        );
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
            fills: FillDemand::Unwanted,
        },
        naming,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    }
}

/// Exercise the same direct handoff from the registry that the CLI and SDK use.
#[derive(Default)]
struct ForwardedVisits(usize);

pub(crate) struct Bound<'a, C, F>(pub(crate) &'a mut C, pub(crate) &'a mut F);
impl<'a, C, F> From<(&'a mut C, &'a mut F)> for Bound<'a, C, F> {
    fn from((consumer, facts): (&'a mut C, &'a mut F)) -> Self {
        Self(consumer, facts)
    }
}
impl NumberedConsumer for ForwardedVisits {
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        F: FactSource + 'a;
}
impl<F: FactSource> ConsumeServicePort for Bound<'_, ForwardedVisits, F> {
    fn consume(self, file: NumberedFile<'_>, _: &mut Symbols) {
        assert_eq!(self.1.completeness(), file.completeness);
        self.0.0 += 1;
    }
}
struct Observe<C>(C);
impl<C: FnMut(NumberedFile<'_>, &mut Symbols)> NumberedConsumer for Observe<C> {
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        F: FactSource + 'a,
        Self: 'a;
}
impl<C: FnMut(NumberedFile<'_>, &mut Symbols), F: FactSource> ConsumeServicePort
    for Bound<'_, Observe<C>, F>
{
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        assert_eq!(self.1.completeness(), file.completeness);
        (self.0.0)(file, symbols);
    }
}
pub(crate) fn observe<R>(
    reader: &mut R,
    request: VisitRequest<'_>,
    symbols: &mut Symbols,
    consume: impl FnMut(NumberedFile<'_>, &mut Symbols),
) -> Result<(), WalkError>
where
    R: NumberedReader,
{
    R::Session::from((reader, &mut Observe(consume))).visit(request, symbols)
}
pub(crate) fn deliver<R, C>(
    reader: &mut R,
    request: VisitRequest<'_>,
    symbols: &mut Symbols,
    consume: &mut C,
) -> Result<(), WalkError>
where
    R: NumberedReader,
    C: NumberedConsumer,
{
    R::Session::from((reader, consume)).visit(request, symbols)
}
fn typed_visit<R, C>(
    reader: &mut R,
    request: VisitRequest<'_>,
    symbols: &mut Symbols,
    consume: &mut C,
) -> Result<(), WalkError>
where
    R: TypedReader,
    C: NumberedConsumer,
{
    R::Session::from((reader, consume)).visit(request, symbols)
}
#[test]
fn rejects_duplicate_visit_and_reuses_the_reader() {
    let kit = Recorder::default();
    let chosen = kit.clone();
    let resets = Arc::new(AtomicUsize::new(usize::MAX));
    let seen = Arc::clone(&resets);
    let walk = numbered(
        move || GatedWalk {
            observed_resets_before_walk: Arc::clone(&seen),
            ..GatedWalk::recorded(&chosen, Metadata::Words)
        },
        crate::author::types_test::fixture_symbols::new(kit.clone()),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    )
    .expect("register");
    let mut reader = walk.open();
    let mut symbols = Symbols::default();
    for (path, file, expected) in [
        ("duplicate.demo", 1, Err(WalkError::Unsupported)),
        ("ok.demo", 2, Ok(())),
    ] {
        let mut consumed = ForwardedVisits::default();
        let result = deliver(
            &mut reader,
            test_visit(path, file, LanguageNaming::Detected),
            &mut symbols,
            &mut consumed,
        );
        assert_eq!(result, expected);
        assert_eq!(reader.retained_kinds(), &[KindBits::from(0_u16)]);
        reader.release_tree();
        assert_eq!(reader.retained_kinds(), &[]);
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
    typed_visit(
        &mut typed,
        test_visit("ok.demo", 3, LanguageNaming::Detected),
        &mut symbols,
        &mut direct,
    )
    .expect("the same consumer accepts a concrete source");
    assert_eq!(direct.0, 1);
    assert_eq!(typed.retained_kinds(), &[]);
    let duplicate = test_visit("duplicate.demo", 4, LanguageNaming::Detected);
    let result = typed_visit(&mut typed, duplicate, &mut symbols, &mut direct);
    assert_eq!(result, Err(WalkError::Unsupported));
    assert_eq!(direct.0, 2);
    assert_eq!(typed.retained_kinds(), &[]);
}

#[test]
fn caught_parser_panic_does_not_detach_the_reader() {
    fn exercise<R>(reader: &mut R)
    where
        R: TypedReader,
    {
        let mut consumer = ForwardedVisits::default();
        let mut symbols = Symbols::default();
        let mut session = R::Session::from((reader, &mut consumer));
        let panic = std::panic::catch_unwind(AssertUnwindSafe(|| {
            session.visit(
                test_visit("panic.demo", 1, LanguageNaming::Detected),
                &mut symbols,
            )
        }));
        let _payload = panic.expect_err("panic must be propagated");
        session
            .visit(
                test_visit("ok.demo", 2, LanguageNaming::Detected),
                &mut symbols,
            )
            .expect("reader survives unwind");
    }
    let kit = Recorder::default();
    let chosen = kit.clone();
    let walk = numbered(
        move || GatedWalk::recorded(&chosen, Metadata::Words),
        crate::author::types_test::fixture_symbols::new(kit.clone()),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    )
    .expect("register");
    exercise(&mut walk.open_typed());
    let _snapshot = kit.snapshot().expect("both walks were closed");
}

#[test]
fn each_open_owns_one_worker_and_reuses_it_across_files() {
    let kit = Recorder::default();
    let chosen = kit.clone();
    let created = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&created);
    let resets = [(); 3].map(|()| Arc::new(AtomicUsize::new(usize::MAX)));
    let seen = resets.clone();
    let scratch = [(); 3].map(|()| Arc::new(AtomicUsize::new(0)));
    let counters = scratch.clone();
    let walk = numbered(
        move || {
            let slot = count.fetch_add(1, Ordering::SeqCst);
            GatedWalk {
                scratch_created: Arc::clone(&counters[slot]),
                observed_resets_before_walk: Arc::clone(&seen[slot]),
                ..GatedWalk::recorded(&chosen, Metadata::Words)
            }
        },
        crate::author::types_test::fixture_symbols::new(kit.clone()),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    )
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
            observe(
                reader,
                test_visit(path, 1, LanguageNaming::Detected),
                &mut symbols,
                |_, _| {}
            ),
            expected,
        );
    }
    observe(
        &mut first,
        test_visit("ok.demo", 2, LanguageNaming::Detected),
        &mut symbols,
        |_, _| {},
    )
    .expect("retry after failure");
    assert_eq!(created.load(Ordering::SeqCst), 3);
    assert_eq!(
        scratch.map(|counter| counter.load(Ordering::SeqCst)),
        [0, 1, 1]
    );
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
        let scratch = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&scratch);
        let walk = numbered(
            move || {
                let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
                GatedWalk {
                    configuration: if first {
                        NO_CONFIGURATION
                    } else {
                        configuration
                    },
                    scratch_created: Arc::clone(&counter),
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
        )
        .expect("initial metadata valid");
        assert!(matches!(walk.try_worker(), Err(WalkError::WorkerMismatch)));
        let mut reader = walk.open();
        for naming in [LanguageNaming::Detected, LanguageNaming::Named] {
            assert_eq!(
                observe(
                    &mut reader,
                    test_visit("ok.demo", 1, naming),
                    &mut Symbols::default(),
                    |_, _| panic!("incompatible worker lent a file")
                ),
                Err(WalkError::WorkerMismatch)
            );
        }
        assert_eq!(observed.load(Ordering::SeqCst), usize::MAX);
        assert_eq!(scratch.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn explicit_vocabulary_reads_still_execute_the_registered_provider() {
    let kit = Recorder::default();
    let chosen = kit.clone();
    let reads = Arc::new(AtomicUsize::default());
    let observed = Arc::clone(&reads);
    let first = AtomicUsize::default();
    let walk = numbered(
        move || {
            let mut worker = GatedWalk::recorded(&chosen, Metadata::Words);
            if first.fetch_add(1, Ordering::SeqCst) == 0 {
                worker.vocabulary_reads = Arc::clone(&observed);
            }
            worker
        },
        crate::author::types_test::fixture_symbols::new(kit.clone()),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    )
    .expect("register");
    let _reader = walk.open_typed();
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    for calls in [2_usize, 3] {
        assert_eq!(walk.vocabulary().kinds.0, [NameText::from("word")]);
        assert_eq!(reads.load(Ordering::SeqCst), calls);
    }
}

#[test]
fn numbered_metadata_belongs_to_the_selected_walk_instance() {
    let make = |metadata| {
        let kit = Recorder::default();
        let chosen = kit.clone();
        numbered(
            move || GatedWalk::recorded(&chosen, metadata),
            crate::author::types_test::fixture_symbols::new(kit.clone()),
            || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
            kit.clone(),
            crate::author::types_test::fixture_trees::new(kit.clone()),
        )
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
            .0
            .contains(&OptionalCapability::DocumentLink)
    );
    assert!(
        words
            .capabilities()
            .0
            .contains(&OptionalCapability::DocumentLink)
    );

    for (walk, expected, carries) in [(&plain, b"root", false), (&words, b"word", true)] {
        let dictionaries = crate::author::types_test::fixture_symbols::new(Off);
        let mut reader = walk.open();
        let mut visit = test_visit("ok.demo", 0_u32, LanguageNaming::Detected);
        visit.words = WordRequest::Wanted;
        let mut visited = false;
        observe(&mut reader, visit, &mut Symbols::default(), |file, _| {
            visited = true;
            assert_eq!(file.words.len(), 1);
            assert_eq!(
                file.words.first() != Some(&ryo_relations::terms::types::Symbol::NO_SYMBOL),
                carries
            );
            let fixed = dictionaries.intern(file.fact_words, TextBytes::from(expected.as_slice()));
            assert_eq!(
                fixed,
                crate::connection::concepts::fixed::factory::new(Off)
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
    let walk = numbered(
        move || GatedWalk {
            observed_resets_before_walk: Arc::clone(&resets),
            observed_buf_cap_before_walk: Arc::clone(&capacity),
            ..GatedWalk::recorded(&chosen, Metadata::RecognitionOnly)
        },
        crate::author::types_test::fixture_symbols::new(kit.clone()),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        kit.clone(),
        crate::author::types_test::fixture_trees::new(kit.clone()),
    )
    .expect("construct walk");
    let mut reader = walk.open();
    let mut symbols = Symbols::default();

    let foreign_detected = observe(
        &mut reader,
        test_visit("foreign.txt", 0_u32, LanguageNaming::Detected),
        &mut symbols,
        |_, _| {},
    );
    assert_eq!(
        foreign_detected,
        Err(WalkError::Unsupported),
        "Detected gates unrecognized path in TypedWalkReader::visit"
    );

    let foreign_named = observe(
        &mut reader,
        test_visit("foreign.txt", 1_u32, LanguageNaming::Named),
        &mut symbols,
        |_, _| {},
    );
    assert_eq!(foreign_named, Ok(()), "Named bypasses extension gating");
    assert_eq!(
        resets_seen.load(Ordering::SeqCst),
        0_usize,
        "gate-refused Detected visit does not invoke walk or reset_after_file"
    );

    let failed = observe(
        &mut reader,
        test_visit("fail.demo", 2_u32, LanguageNaming::Detected),
        &mut symbols,
        |_, _| {},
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

    let third = observe(
        &mut reader,
        test_visit("ok.demo", 3_u32, LanguageNaming::Detected),
        &mut symbols,
        |_, _| {},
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

struct StubWalk;

impl Fillers for StubWalk {
    type Instruments = Off;
    fn instruments(&self) -> &Self::Instruments {
        &Off
    }
    type File<'f> = ();
    type Renderer = NoSyntaxRenderer;
    ryo_relations::each_relation!(crate::no_fillers);
    fn completeness(&self, _file: &()) -> FileCompleteness {
        FileCompleteness {
            syntax: SyntaxCompleteness::Complete,
            lexical: SyntaxCompleteness::Complete,
        }
    }
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn fills_are_complete(&self, _file: &()) -> FillCompleteness {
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
        TextCarriage::Omitted
    }
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

impl WalkProviderServicePort for StubWalk {
    type UseCase<'a, Tree: TreeRead, V: ParsedVisitServicePort<Self> + 'a> =
        WalkUseCaseImpl<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;

    type Scratch = EmptyScratchReader;
    fn parser_scratch(&self) -> Self::Scratch {
        EmptyScratchReader
    }
    const KIND_COUNT: Count = Count(1_usize);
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
        Recognition::Declines
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
}

impl<Tree: TreeRead, V: ParsedVisitServicePort<StubWalk>> WalkServicePort
    for WalkUseCaseImpl<(&StubWalk, &mut Tree, &mut EmptyScratchReader, &mut V)>
{
    fn walk(&mut self, _: WalkRequest<'_>) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

#[test]
fn numbered_walk_accessors_and_debug() {
    let numbered = numbered(
        || StubWalk,
        crate::author::types_test::fixture_symbols::new(Off),
        || crate::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::author::types_test::fixture_trees::new(Off),
    )
    .expect("the empty vocabulary is valid");
    check(&numbered);
    assert!(format!("{numbered:?}").contains("NumberedService"));
}
fn check(service: &impl NumberedServicePort) {
    assert_eq!(service.uses_project(), ProjectUse::Ignores);
    assert_eq!(service.vocabulary().fields.0.len(), 0);
    let worker = service.try_worker().expect("matching configuration");
    assert_eq!(worker.uses_project(), ProjectUse::Ignores);
    let reader = service.open_typed();
    assert!(format!("{reader:?}").contains("TypedWalkReader"));
}

pub(crate) fn numbered<I, W, D, S>(
    workers: W,
    dictionaries: D,
    select_table: impl FnOnce() -> S,
    kit: I,
    trees: impl TreesServicePort,
) -> Result<impl NumberedServicePort<Worker = W::Worker> + Debug, FixedNamesError>
where
    I: Instruments,
    W: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>,
    D: InternServicePort<Instruments = I>,
    S: TokenWordsServicePort + Send + Sync + 'static,
{
    let cells = ryo_relations::cells::factory::new(kit.clone());
    let checked = CheckedVocabulary::try_from((
        workers,
        ryo_language::author::factory::new(dictionaries, kit.clone()),
        &kit,
    ))?;
    let visits = parsed_file_visit::factory::new(
        facts::factory::new(filler_writer::factory::new(cells, kit.clone()), kit.clone()),
        kit.clone(),
    );
    let catalog = crate::author::types_test::fixture_terms::catalog(kit.clone());
    let description = ryo_relations::description::factory::new(kit.clone());
    Ok(super::factory::new(
        checked,
        ReaderParts {
            tokens: select_table(),
            trees,
            visits,
        },
        kit,
        catalog,
        description,
    ))
}

/// A permissive adapter that accepts every count but never publishes a file.
#[derive(Clone)]
struct DroppedModel(Arc<AtomicUsize>);

impl ParsedFileVisitServicePort<Recorder> for DroppedModel {
    fn validate(&self, _: Count) -> Result<(), WalkError> {
        Ok(())
    }
    type Session<'a, 'b, W, L, T, C>
        = Self
    where
        Self: 'a,
        'b: 'a,
        W: Fillers<Instruments = Recorder> + 'a,
        L: TreeLookupServicePort + 'a,
        T: TokenWordsServicePort + 'a,
        C: NumberedConsumer + 'a;
}

impl<W, L, T, C>
    From<(
        &Self,
        &W,
        &FieldNames,
        &mut NumberedVisitState<'_>,
        &mut C,
        &L,
        &T,
    )> for DroppedModel
{
    fn from(
        parts: (
            &Self,
            &W,
            &FieldNames,
            &mut NumberedVisitState<'_>,
            &mut C,
            &L,
            &T,
        ),
    ) -> Self {
        parts.0.clone()
    }
}

impl<W> ParsedVisitServicePort<W> for DroppedModel
where
    W: Fillers,
{
    fn visit<'file>(&mut self, _: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
        let _prior = self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn unchecked_visit_policy_cannot_hide_a_dropped_model_or_receive_the_second_callback() {
    let kit = Recorder::default();
    let worker_kit = kit.clone();
    let workers = move || GatedWalk::recorded(&worker_kit, Metadata::Words);
    let calls = Arc::new(AtomicUsize::default());
    let checked = CheckedVocabulary::try_from((
        workers,
        crate::author::factory::new(
            crate::author::types_test::fixture_symbols::new(kit.clone()),
            kit.clone(),
        ),
        &kit,
    ))
    .expect("valid grammar");
    let walk = super::factory::new(
        checked,
        ReaderParts {
            tokens: crate::author::concepts::token_words::factory::new(
                author_fixture::table(),
                kit.clone(),
            ),
            trees: crate::author::types_test::fixture_trees::new(kit.clone()),
            visits: DroppedModel(Arc::clone(&calls)),
        },
        kit.clone(),
        crate::author::types_test::fixture_terms::catalog(kit.clone()),
        ryo_relations::description::factory::new(kit),
    );
    let mut reader = walk.open();
    let mut consumer = ForwardedVisits::default();
    let mut symbols = Symbols::default();
    for (path, count) in [("ok.demo", 1), ("duplicate.demo", 2)] {
        let result = deliver(
            &mut reader,
            test_visit(path, 1, LanguageNaming::Detected),
            &mut symbols,
            &mut consumer,
        );
        assert_eq!(result, Err(WalkError::Unsupported));
        assert_eq!(calls.load(Ordering::SeqCst), count);
        assert_eq!(consumer.0, 0);
    }
}
