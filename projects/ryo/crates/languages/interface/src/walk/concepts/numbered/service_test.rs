//! Unit tests for `NumberedWalk` validation and walk error mapping.

mod workers;

use super::interface::NumberedServicePort;
use super::schema::{CheckedVocabulary, ReaderParts};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::errors::FixedNamesError;
use crate::author::types::SyntaxCompleteness;
use crate::author::types::{ByteSlice, FixedNames, SourcePath};
use crate::author::types_test::author_fixture;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::fillers::types::NoSyntaxRenderer;
use crate::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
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
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::rows::types::TextCarriage;
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_symbols::intern::interface::InternServicePort;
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
    let mut symbols = Symbols::empty();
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
    let mut symbols = Symbols::empty();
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
    let mut symbols = Symbols::empty();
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
        let mut symbols = Symbols::empty();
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
