//! Worker lifecycle, metadata isolation, gating, and visit-policy tests for `numbered`.

use super::{
    ForwardedVisits, GatedWalk, Metadata, WalkUseCaseImpl, deliver, numbered, observe, test_visit,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::concepts::token_words::interface::TokenWordsServicePort;
use crate::author::types::{FixedWord, SourcePath, SyntaxCompleteness};
use crate::author::types_test::author_fixture;
use crate::connection::concepts::fillers::interface::{
    FileNotes, FillersServicePort as Fillers, NamedFills,
};
use crate::connection::concepts::fillers::types::NoSyntaxRenderer;
use crate::connection::concepts::fixed::interface::FixedServicePort as _;
use crate::connection::concepts::parsed_file_visit::interface::{
    ParsedFileVisitServicePort, ParsedVisitServicePort,
};
use crate::connection::concepts::parsed_file_visit::types::{NumberedVisitState, ParsedFile};
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use crate::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use crate::connection::errors::WalkError;
use crate::connection::types::{
    Coverage, FileCompleteness, FileRelation, FillCompleteness, LanguageNaming, ProjectUse,
    Recognition, WalkRequest, WordRequest,
};
use crate::walk::concepts::numbered::interface::NumberedServicePort;
use crate::walk::concepts::numbered::schema::{CheckedVocabulary, ReaderParts};
use crate::walk::concepts::walk_provider::interface::{WalkProviderServicePort, WalkServicePort};
use crate::walk::concepts::walk_provider::types::EmptyScratchReader;
use crate::walk::constants::NO_CONFIGURATION;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::rows::types::TextCarriage;
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{Count, NameText};
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort as TreeRead;
use ryo_tree::tree_read::types::KindBits;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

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
    let mut symbols = Symbols::empty();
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
                    &mut Symbols::empty(),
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
        observe(&mut reader, visit, &mut Symbols::empty(), |file, _| {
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
    let mut symbols = Symbols::empty();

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
        WalkVocabulary::empty()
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
    let walk = super::super::factory::new(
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
    let mut symbols = Symbols::empty();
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
