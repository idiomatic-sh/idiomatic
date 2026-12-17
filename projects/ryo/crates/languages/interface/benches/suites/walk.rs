//! Replay and synthetic growth workloads for `walk`.
use crate::author_fixture;
use crate::language_capture::LanguageFixture;
use crate::numbered_fake::{BatchScratch, BatchWalkFactory, LayerObservation};
use crate::store_table::{PreparedShape, Store};
use crate::walk_requests::{ParseMemoryReplay, ScratchReplay};
use crate::{language_capture, numbered_fake, store_table};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::{SymbolText, Symbols};
use ryo_language::author::types::{ByteSlice, SourcePath, SyntaxCompleteness};
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use ryo_language::connection::concepts::language_connection::interface::WalkEngineServicePort as _;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, TypedReaderServicePort as _,
};
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    FactAnswer, FieldRequest, FileCompleteness, LanguageNaming, NoteRequest, VisitRequest,
    WalkRequest, WordRequest,
};
use ryo_language::walk::concepts::numbered::interface::LanguageRegistration;
use ryo_language::walk::concepts::numbered::schema::NumberedWalk;
use ryo_language::walk::concepts::parse_memory::interface::ParseMemory as _;
use ryo_language::walk::concepts::parse_memory::service::ParseMemoryService;
use ryo_language::walk::concepts::parse_memory::types::{
    HeapBytes, ParseMemorySample, ScratchShrinkSample,
};
use ryo_language::walk::interface::WalkScratch as _;
use ryo_operators::prepare::types::{ColumnSet, Demand};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::Symbol;
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{ByteSpan, Position};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_read::types::{Element, FileSummary};
use ryo_tree::trees::interface::TreesServicePort as FileTrees;
use std::collections::HashMap;
use std::hint;

/// Verify that this fixture rejects an omitted reset and permits reuse after reset.
fn check_fixture_reset_guard() -> Result<(), ReplayError> {
    let mut scratch = BatchScratch::default();
    if scratch.enter().is_err() || scratch.enter() != Err(WalkError::Library) {
        return Err(ReplayError::new("unguarded reuse of file scratch"));
    }
    scratch.reset_after_file();
    scratch
        .enter()
        .map_err(|error| ReplayError::new(format!("scratch was not released: {error}")))
}

/// `NumberedConsumer` filling `Relation::TokenLink` into a local pooled mock `TableFill`.
struct StoreWalkConsumer<'s> {
    /// Pooled worker store accepting filled columns.
    store: &'s mut Store<Off>,
    /// Prepared 5-column `token-link` shape.
    shape: &'s PreparedShape,
    /// Demand passed to `FactSource::fill`.
    demand: &'s Demand,
    /// Accumulated totals across the batch.
    observed: WalkObserved,
}

impl NumberedConsumer for StoreWalkConsumer<'_> {
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, _symbols: &mut Symbols)
    where
        F: FactSource + ?Sized + 'file,
    {
        self.observed.files = self.observed.files.saturating_add(1_u64);
        let elems =
            u64::try_from(usize::from(FileSummary::from(file.tree).elements)).unwrap_or(u64::MAX);
        self.observed.elements = self.observed.elements.saturating_add(elems);
        let non_empty = file
            .words
            .iter()
            .filter(|&&word| word != Symbol::NO_SYMBOL)
            .count();
        self.observed.token_words = self
            .observed
            .token_words
            .saturating_add(u64::try_from(non_empty).unwrap_or(u64::MAX));

        let mut sink = self.store.write_filled(self.shape);
        let answer = file
            .facts
            .fill(Relation::TokenLink, self.demand, file.fact_words, &mut sink);
        if matches!(answer, FactAnswer::Answered(_))
            && let Ok(slot) = sink.filled()
        {
            let table = self.store.bound(&slot);
            let rows =
                u64::try_from(usize::from(self.store.read(&table).rows())).unwrap_or(u64::MAX);
            self.observed.filled_rows = self.observed.filled_rows.saturating_add(rows);
        }
    }
}

/// Observed totals from one `WalkReplay` run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WalkObserved {
    /// Files walked in the batch.
    files: u64,
    /// Total `FileTree` elements built across all files.
    elements: u64,
    /// Total non-`NO_SYMBOL` token words interned by `NumberedWalk`.
    token_words: u64,
    /// Total `token-link` rows filled into the local pooled table mock during single-parse visits.
    filled_rows: u64,
    /// Whether `walk.projections()` reports the expected native tree projections.
    projections_ok: bool,
}

/// Prepared state for one `WalkReplay` iteration.
pub(crate) struct WalkPrepared<I, D, T>
where
    I: Instruments,
    T: FileTrees,
{
    /// Constructed `NumberedWalk` bound to the replay's measuring kit.
    walk: NumberedWalk<BatchWalkFactory<I>, I, D, SymbolTableService, T>,

    /// Multi-file batch descriptors (`path`, `source`).
    inputs: Vec<(String, Vec<u8>)>,
}

/// Replay `WalkUseCase` + `NumberedWalk` single-parse visits across all four corpora.
pub(crate) struct WalkReplay;

impl<I, D, R> ReplayCase<I, (I, D, R)> for WalkReplay
where
    I: Instruments,
    D: Dictionaries<Instruments = I>,
    R: LanguageRegistration<I, Table = SymbolTableService>,
{
    const OPERATION: OperationId = OperationId::new("language.walk.visit_batch");
    type Prepared = WalkPrepared<I, D, R::Trees>;
    type Expected = WalkObserved;
    type Output<'a> = Result<WalkObserved, ReplayError>;

    fn prepare(
        capture: &Capture,
        (kit, dictionaries, policy): (I, D, R),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_fixture_reset_guard()?;
        let fixture: LanguageFixture = language_capture::decode_capture(capture)?;
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<I, (I, D, R)>>::OPERATION,
            fixture.files.len(),
        )?;
        let (files, elements, token_words, filled_rows) = fixture.expected.walk();
        let expected = WalkObserved {
            files,
            elements,
            token_words,
            filled_rows,
            projections_ok: true,
        };
        let mut files_map = HashMap::with_capacity(fixture.files.len());
        let mut inputs = Vec::with_capacity(fixture.files.len());
        for (idx, file) in fixture.files.into_iter().enumerate() {
            let ordinal = u32::try_from(idx).unwrap_or(u32::MAX);
            inputs.push((file.path.clone(), file.source.clone()));
            let _prev = files_map.insert(ordinal, file);
        }
        let walk = NumberedWalk::try_from((
            BatchWalkFactory::new(kit.clone(), files_map),
            dictionaries,
            || policy.symbol_table(),
            kit.clone(),
            policy.trees().clone(),
        ))
        .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: WalkPrepared { walk, inputs },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let walk = &state.walk;
        let projections_ok =
            walk.projections() == [Relation::SemanticSyntax, Relation::SemanticChild];
        let inputs = &state.inputs;
        let mut observed = std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    let mut store = store_table::open_worker(Off);
                    let shape = store.prepare(&numbered_fake::token_link_shape());
                    let demand = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
                    let mut reader = walk.open_typed();
                    let mut symbols = Symbols::default();
                    let mut consumer = StoreWalkConsumer {
                        store: &mut store,
                        shape: &shape,
                        demand: &demand,
                        observed: WalkObserved::default(),
                    };

                    for (idx, (path, source)) in inputs.iter().enumerate() {
                        let request = WalkRequest {
                            path: SourcePath::from(path.as_str()),
                            file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                            source: ByteSlice::from(source.as_slice()),
                            fields: FieldRequest::Unwanted,
                        };
                        reader
                            .visit(
                                VisitRequest {
                                    request,
                                    naming: LanguageNaming::Detected,
                                    notes: NoteRequest::Wanted,
                                    words: WordRequest::Wanted,
                                },
                                &mut symbols,
                                &mut consumer,
                            )
                            .map_err(|error| ReplayError::new(format!("visit {path}: {error}")))?;
                    }
                    Ok::<_, ReplayError>(consumer.observed)
                })
                .join()
                .map_err(|_panic| ReplayError::new("walk worker panicked"))?
        })?;
        observed.projections_ok = projections_ok;
        Ok(observed)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let actual = match actual {
            Ok(observation) => observation,
            Err(error) => {
                checks.check("files-walked", Err(error));
                return;
            }
        };
        checks.check(
            "files-walked",
            (actual.files == expected.files)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "walk files mismatch: expected {}, observed {}",
                        expected.files, actual.files
                    ))
                }),
        );
        checks.check(
            "elements",
            (actual.elements == expected.elements)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "walk elements mismatch: expected {}, observed {}",
                        expected.elements, actual.elements
                    ))
                }),
        );
        checks.check(
            "token-words",
            (actual.token_words == expected.token_words)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "walk token_words mismatch: expected {}, observed {}",
                        expected.token_words, actual.token_words
                    ))
                }),
        );
        checks.check(
            "filled-rows",
            (actual.filled_rows == expected.filled_rows)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "walk filled_rows mismatch: expected {}, observed {}",
                        expected.filled_rows, actual.filled_rows
                    ))
                }),
        );
        checks.check(
            "projections",
            (actual.projections_ok == expected.projections_ok)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "walk projections mismatch: expected {}, observed {}",
                        expected.projections_ok, actual.projections_ok
                    ))
                }),
        );
    }
}

/// Divan growth workload timing `NumberedWalk` single-parse visits across `count` files
/// into reused `FileTree`, `Symbols`, and local pooled mock `TableFill`.
pub(crate) fn visit_batch(bencher: Bencher<'_, '_>, count: u32) {
    let file_count = usize::try_from(count).unwrap_or(usize::MAX);
    let mut files_map = HashMap::with_capacity(file_count);
    let mut inputs = Vec::with_capacity(file_count);
    for idx in 0_u32..count {
        let file = crate::walk_requests::synthetic_walk_file(idx);
        inputs.push((file.path.clone(), file.source.clone()));
        let _prev = files_map.insert(idx, file);
    }
    let Ok(walk) = NumberedWalk::try_from((
        BatchWalkFactory::new(Off, files_map),
        crate::fixture_symbols::new(Off),
        || ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::fixture_trees::new(Off),
    )) else {
        return;
    };
    let mut store = store_table::open_worker(Off);
    let shape = store.prepare(&numbered_fake::token_link_shape());
    let demand = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let mut boxed_reader = walk.open();
    if let Some((first_path, first_source)) = inputs.first() {
        let mut probe_symbols = Symbols::default();
        let mut visited_elements = 0_usize;
        let probe_req = WalkRequest {
            path: SourcePath::from(first_path.as_str()),
            file: FileId::from(0_u32),
            source: ByteSlice::from(first_source.as_slice()),
            fields: FieldRequest::Unwanted,
        };
        let visit_res = boxed_reader.visit(
            VisitRequest {
                request: probe_req,
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Wanted,
                words: WordRequest::Wanted,
            },
            &mut probe_symbols,
            &mut |file, _symbols| {
                visited_elements = usize::from(FileSummary::from(file.tree).elements);
            },
        );
        assert_eq!(
            visit_res,
            Ok(()),
            "erased NumberedReader visits first synthetic file cleanly"
        );
        assert_eq!(
            visited_elements, 6_usize,
            "erased NumberedReader populates all six synthetic tree elements"
        );
    }
    let mut reader = walk.open_typed();
    let mut symbols = Symbols::default();

    bencher.bench_local(|| {
        let mut consumer = StoreWalkConsumer {
            store: &mut store,
            shape: &shape,
            demand: &demand,
            observed: WalkObserved::default(),
        };
        for (idx, (path, source)) in inputs.iter().enumerate() {
            let request = WalkRequest {
                path: SourcePath::from(path.as_str()),
                file: FileId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
                source: ByteSlice::from(source.as_slice()),
                fields: FieldRequest::Unwanted,
            };
            let result = reader.visit(
                VisitRequest {
                    request,
                    naming: LanguageNaming::Detected,
                    notes: NoteRequest::Wanted,
                    words: WordRequest::Wanted,
                },
                &mut symbols,
                &mut consumer,
            );
            assert_eq!(result, Ok(()), "failed synthetic visit of {path}");
        }
        let _observed = hint::black_box(consumer.observed);
    });
}

/// Owned observation buffers reserved before the numbered reader runs.
#[derive(Default)]
struct NumberedObservation {
    /// Element values borrowed only during delivery.
    rows: Vec<(u16, ByteSpan)>,
    /// One entry per tree element, including the no-symbol slots.
    words: Vec<Symbol>,
    /// The requested per-file project notes.
    notes: Vec<u8>,
    /// Completion status for each consumer visit.
    visits: Vec<FileCompleteness>,
}

impl NumberedConsumer for NumberedObservation {
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, _symbols: &mut Symbols)
    where
        F: FactSource + ?Sized + 'file,
    {
        self.rows.extend(
            (0_u32..)
                .zip(FileSummary::from(file.tree).kinds)
                .map(|(id, kind)| {
                    (
                        u16::from(*kind),
                        Element::from((file.tree, Position::from(id))).span,
                    )
                }),
        );
        self.words.extend_from_slice(file.words);
        self.notes.extend_from_slice(file.notes.as_ref());
        self.visits.push(file.completeness);
    }
}

/// Own the source and the reader's output so all spelling lookups happen after timing.
pub(crate) struct SingleVisit<D, T: FileTrees> {
    /// Worker-bound numbered walker.
    walk: NumberedWalk<BatchWalkFactory<ComponentKit>, ComponentKit, D, SymbolTableService, T>,
    /// Path supplied to the walk.
    path: String,
    /// File bytes that token extents address.
    source: Vec<u8>,

    /// File-local symbol table for resolving observed spellings.
    symbols: Symbols,
    /// Outputs captured by the consumer.
    observed: NumberedObservation,
}

/// Replay the first file's complete numbered tree and word sequence.
pub(crate) struct NumberedReplay;
impl<D: Dictionaries<Instruments = ComponentKit>, T: FileTrees>
    ReplayCase<RecordingKit, (ComponentKit, D, T)> for NumberedReplay
{
    const OPERATION: OperationId = OperationId::new("language.walk");
    type Prepared = SingleVisit<D, T>;
    type Expected = (String, Vec<String>);
    type Output<'a> = (&'a SingleVisit<D, T>, Result<(), WalkError>);
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, trees): (ComponentKit, D, T),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        SingleVisit::prepare(
            <Self as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::OPERATION,
            capture,
            kit,
            dictionaries,
            trees,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let request = WalkRequest {
            path: SourcePath::from(state.path.as_str()),
            file: FileId::from(0),
            source: ByteSlice::from(state.source.as_slice()),
            fields: FieldRequest::Unwanted,
        };
        let visit = VisitRequest {
            request,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            words: WordRequest::Wanted,
        };
        let result = state
            .walk
            .open_typed()
            .visit(visit, &mut state.symbols, &mut state.observed);
        (state, result)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (file, result) = actual;
        let visited = result.is_ok()
            && file.observed.visits
                == [FileCompleteness {
                    syntax: SyntaxCompleteness::Complete,
                    lexical: SyntaxCompleteness::Complete,
                }];
        let source = ByteSlice::from(file.source.as_slice());
        let ordered = file
            .observed
            .words
            .iter()
            .enumerate()
            .map(|(index, &word)| {
                let &(kind, span) = file
                    .observed
                    .rows
                    .get(index)
                    .ok_or_else(|| ReplayError::new("word vector exceeds element count"))?;
                let spelling = if word == Symbol::NO_SYMBOL {
                    "-".to_owned()
                } else {
                    let SymbolText::Text(text) =
                        author_fixture::table().text_of(&file.symbols, source, word)
                    else {
                        return Err(ReplayError::new("unreadable token spelling"));
                    };
                    format!("{:?}", <&str>::from(text).as_bytes())
                };
                Ok(format!(
                    "{kind} {} {} {spelling}",
                    u32::from(span.start),
                    u32::from(span.end)
                ))
            })
            .collect::<Result<Vec<_>, ReplayError>>();
        for (name, matched) in [
            ("visit-completed", visited),
            ("path-notes", file.observed.notes == expected.0.as_bytes()),
            (
                "numbered-elements",
                file.observed.rows.len() == expected.1.len()
                    && ordered.as_ref().is_ok_and(|values| values == &expected.1),
            ),
        ] {
            checks.check(
                name,
                matched.then_some(()).ok_or_else(|| {
                    ReplayError::new(format!("{name} differs from numbered file reference"))
                }),
            );
        }
    }
}

impl<D: Dictionaries<Instruments = ComponentKit>, T: FileTrees> SingleVisit<D, T> {
    /// Prepare the first file with a selected worker clock.
    fn prepare(
        operation: OperationId,
        capture: &Capture,
        kit: ComponentKit,
        dictionaries: D,
        trees: T,
    ) -> Result<Preparation<Self, (String, Vec<String>)>, ReplayError> {
        language_capture::check_operation_count(capture, operation, 1)?;
        let record = language_capture::decode_capture(capture)?
            .files
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing first file"))?;
        let path = record.path.clone();
        let source = record.source.clone();
        let mut reference = str::from_utf8(capture.file("first-walk.capture")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .lines();
        let notes = reference
            .next()
            .ok_or_else(|| ReplayError::new("missing expected notes"))?
            .to_owned();
        let elements = reference.map(str::to_owned).collect::<Vec<_>>();
        if elements.is_empty() {
            return Err(ReplayError::new("missing first file elements"));
        }

        let walk = NumberedWalk::try_from((
            BatchWalkFactory::new(kit.clone(), HashMap::from([(0_u32, record)])),
            dictionaries,
            || {
                ryo_language::author::concepts::token_words::factory::new(
                    author_fixture::table(),
                    Off,
                )
            },
            kit,
            trees,
        ))
        .map_err(|error| ReplayError::new(error.to_string()))?;
        let observed = NumberedObservation {
            rows: Vec::with_capacity(elements.len()),
            words: Vec::with_capacity(elements.len()),
            notes: Vec::with_capacity(notes.len()),
            visits: Vec::with_capacity(1),
        };
        Ok(Preparation {
            prepared: SingleVisit {
                walk,
                path,
                source,

                symbols: Symbols::default(),
                observed,
            },
            expected: (notes, elements),
        })
    }
}

/// Measure either word interning or the complete numbered visitor during the same typed visit.
pub(crate) struct VisitReplay<const NUMBERED_VISIT: bool>;
impl<const NUMBERED_VISIT: bool, D: Dictionaries<Instruments = ComponentKit>, T: FileTrees>
    ReplayCase<RecordingKit, (ComponentKit, D, T)> for VisitReplay<NUMBERED_VISIT>
{
    const OPERATION: OperationId = OperationId::new(if NUMBERED_VISIT {
        "language.numbered_visit"
    } else {
        "language.token_words"
    });
    type Prepared = SingleVisit<D, T>;
    type Expected = (String, Vec<String>);
    type Output<'a> = (&'a SingleVisit<D, T>, Result<(), WalkError>);
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, trees): (ComponentKit, D, T),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        SingleVisit::prepare(
            <Self as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::OPERATION,
            capture,
            kit,
            dictionaries,
            trees,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <NumberedReplay as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <NumberedReplay as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::verify(
            expected, actual, checks,
        );
    }
}

/// Freeze a linked grammar's base and observe the exact slots exposed to a real file visit.
pub(crate) struct VocabularyReplay;
/// Slot zero is the empty symbol. Challenge a real spelling without shifting the slots.
#[derive(Eq, PartialEq)]
pub(crate) struct FrozenSlots(Vec<Vec<u8>>);

impl Counterexample<VocabularyReplay> for FrozenSlots {
    fn change(&mut self) -> Result<(), ReplayError> {
        let spelling = self
            .0
            .iter_mut()
            .find(|word| !word.is_empty())
            .ok_or_else(|| ReplayError::new("no frozen spelling to challenge"))?;
        Counterexample::<VocabularyReplay>::change(spelling)
    }
}

impl<D: Dictionaries<Instruments = ComponentKit>, T: FileTrees>
    ReplayCase<RecordingKit, (ComponentKit, D, T)> for VocabularyReplay
{
    const OPERATION: OperationId = OperationId::new("language.vocabulary.freeze");
    type Prepared = (
        BatchWalkFactory<ComponentKit>,
        ComponentKit,
        D,
        T,
        String,
        Vec<u8>,
    );
    type Expected = FrozenSlots;
    type Output<'a> = Result<LayerObservation<D>, ReplayError>;
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, trees): (ComponentKit, D, T),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<RecordingKit, (ComponentKit, D, T)>>::OPERATION,
            1,
        )?;
        let record = language_capture::decode_capture(capture)?
            .files
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing vocabulary input"))?;
        let path = record.path.clone();
        let source = record.source.clone();

        let expected = str::from_utf8(capture.file("base-words.capture")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .lines()
            .map(|line| line.as_bytes().to_vec())
            .collect();
        Ok(Preparation {
            prepared: (
                BatchWalkFactory::new(kit.clone(), HashMap::from([(0, record)])),
                kit,
                dictionaries,
                trees,
                path,
                source,
            ),
            expected: FrozenSlots(expected),
        })
    }
    fn run(
        (factory, kit, dictionaries, trees, path, source): &mut Self::Prepared,
    ) -> Self::Output<'_> {
        let walk = NumberedWalk::try_from((
            factory.clone(),
            dictionaries.clone(),
            || {
                ryo_language::author::concepts::token_words::factory::new(
                    author_fixture::table(),
                    Off,
                )
            },
            kit.clone(),
            trees.clone(),
        ))
        .map_err(|error| ReplayError::new(error.to_string()))?;
        let request = WalkRequest {
            path: SourcePath::from(path.as_str()),
            file: FileId::from(0),
            source: ByteSlice::from(source.as_slice()),
            fields: FieldRequest::Unwanted,
        };
        let visit = VisitRequest {
            request,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            words: WordRequest::Unwanted,
        };
        let mut observed = LayerObservation {
            dictionaries: dictionaries.clone(),
            fact: None,
            named: None,
            independent: false,
        };
        walk.open_typed()
            .visit(visit, &mut Symbols::default(), &mut observed)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(observed)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        for (name, matches) in [
            (
                "fact-slots",
                actual
                    .as_ref()
                    .is_ok_and(|layers| layers.fact.as_ref() == Some(&expected.0)),
            ),
            (
                "named-slots",
                actual
                    .as_ref()
                    .is_ok_and(|layers| layers.named.as_ref() == Some(&expected.0)),
            ),
            (
                "private-file-spelling",
                actual.as_ref().is_ok_and(|layers| layers.independent),
            ),
        ] {
            checks.check(
                name,
                matches.then_some(()).ok_or_else(|| {
                    ReplayError::new(format!("{name} differs from frozen vocabulary reference"))
                }),
            );
        }
    }
}

impl Counterexample<WalkReplay> for WalkObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<WalkReplay>::change(&mut self.token_words)
    }
}

impl ParseMemoryReplay {
    /// Measure one prepared sample through the production walk service.
    pub(crate) fn measure(
        (linked, source, ceiling, peaks, kit): &mut <Self as ReplayCase<RecordingKit>>::Prepared,
    ) -> <Self as ReplayCase<RecordingKit>>::Output<'_> {
        let mut calls = 0_usize;
        let result = ParseMemoryService::new(kit).check_multiplier(
            linked,
            ParseMemorySample {
                path: SourcePath::from("contract.fixture"),
                source: ByteSlice::from(source.as_slice()),
                max_multiplier: *ceiling,
            },
            || {
                let bytes = peaks.get(calls).copied().unwrap_or(usize::MAX);
                calls += 1;
                HeapBytes::from(bytes)
            },
        );
        (result, calls)
    }
}

impl ScratchReplay {
    /// Measure one prepared sample through the production walk service.
    pub(crate) fn measure(
        (linked, large, tiny, limit, live, kit): &mut <Self as ReplayCase<RecordingKit>>::Prepared,
    ) -> <Self as ReplayCase<RecordingKit>>::Output<'_> {
        let mut calls = 0_usize;
        let result = ParseMemoryService::new(kit).check_scratch_high_water_shrink(
            linked,
            ScratchShrinkSample {
                path: SourcePath::from("contract.fixture"),
                large_source: ByteSlice::from(large.as_slice()),
                tiny_source: ByteSlice::from(tiny.as_slice()),
                max_retained_bytes: *limit,
            },
            || {
                let bytes = live.get(calls).copied().unwrap_or(usize::MAX);
                calls += 1;
                HeapBytes::from(bytes)
            },
        );
        (result, calls)
    }
}
