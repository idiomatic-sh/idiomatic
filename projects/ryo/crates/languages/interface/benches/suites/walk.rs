//! Replay and synthetic growth workloads for `walk`.
use crate::author_fixture;
use crate::language_capture::LanguageFixture;
use crate::numbered_fake::{BatchScratch, BatchWalkFactory, LayerObservation};
use crate::numbered_fake::{StoreWalkConsumer, WalkObserved};
use crate::visit_fixture::Bound;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::interface::AuthorServicePort as _;
use ryo_language::author::schema::CheckedNames;
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as _;
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort as _;

use ryo_language::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, TypedReaderServicePort, VisitServicePort as _,
};
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort as _;

use crate::{language_capture, numbered_fake, store_table};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::{SymbolText, Symbols};
use ryo_language::author::types::{ByteSlice, SourcePath, SyntaxCompleteness};
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use ryo_language::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{
    FieldRequest, FileCompleteness, FillDemand, LanguageNaming, NoteRequest, VisitRequest,
    WalkRequest, WordRequest,
};

use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort as _;
use ryo_operators::prepare::types::{ColumnSet, Demand};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::Symbol;
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;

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

/// Prepared state for one `WalkReplay` iteration.
pub(crate) struct WalkPrepared<W> {
    /// Worker bound to the replay's measuring kit.
    walk: W,
    /// Multi-file batch descriptors (`path`, `source`).
    inputs: Vec<(String, Vec<u8>)>,
}

/// Replay `WalkServicePort` + `NumberedWalk` single-parse visits across all four corpora.
pub(crate) struct WalkReplay;

impl<
    I: Instruments,
    W: NumberedServicePort + 'static,
    F: FnOnce(BatchWalkFactory<I>) -> Result<W, FixedNamesError>,
> ReplayCase<I, (I, F)> for WalkReplay
{
    const OPERATION: OperationId = OperationId::new("language.walk.visit_batch");
    type Prepared = WalkPrepared<W>;
    type Expected = WalkObserved;
    type Output<'a> = Result<WalkObserved, ReplayError>;

    fn prepare(
        capture: &Capture,
        (kit, build): (I, F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_fixture_reset_guard()?;
        let fixture: LanguageFixture = language_capture::decode_capture(capture)?;
        language_capture::check_operation_count(
            capture,
            <Self as ReplayCase<I, (I, F)>>::OPERATION,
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
        let walk = build(BatchWalkFactory::new(kit, files_map))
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
                            fills: FillDemand::Unwanted,
                        };
                        crate::visit_fixture::visit(
                            &mut reader,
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
    let Ok(walk) = crate::numbering::new(
        BatchWalkFactory::new(Off, files_map).with_cells(ryo_relations::cells::factory::new(Off)),
        crate::fixture_symbols::new(Off),
        || ryo_language::author::concepts::token_words::factory::new(author_fixture::table(), Off),
        Off,
        crate::fixture_trees::new(Off),
        crate::visit_fixture::cells(),
    ) else {
        return;
    };
    let mut store = store_table::open_worker(Off);
    let shape = store.prepare(&numbered_fake::token_link_shape());
    let demand = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let mut boxed_reader = walk.open();
    if let Some((first_path, first_source)) = inputs.first() {
        let mut probe_symbols = Symbols::default();
        let mut observed = NumberedObservation::default();
        let probe_req = WalkRequest {
            path: SourcePath::from(first_path.as_str()),
            file: FileId::from(0_u32),
            source: ByteSlice::from(first_source.as_slice()),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        };
        let visit_res = visit_batch_reader(
            &mut boxed_reader,
            VisitRequest {
                request: probe_req,
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Wanted,
                words: WordRequest::Wanted,
            },
            &mut probe_symbols,
            &mut observed,
        );
        assert_eq!(
            visit_res,
            Ok(()),
            "batch NumberedReader visits first synthetic file cleanly"
        );
        assert_eq!(
            observed.rows.len(),
            6_usize,
            "batch NumberedReader populates all six synthetic tree elements"
        );
    }
    NumberedReaderServicePort::release_tree(&mut boxed_reader);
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
                fills: FillDemand::Unwanted,
            };
            let result = crate::visit_fixture::visit(
                &mut reader,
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
    TypedReaderServicePort::release_tree(&mut reader);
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
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<F: FactSource> ConsumeServicePort for Bound<'_, NumberedObservation, F> {
    fn consume(self, file: NumberedFile<'_>, _symbols: &mut Symbols) {
        let target = self.0;
        target.rows.extend(
            (0_u32..)
                .zip(FileSummary::from(file.tree).kinds)
                .map(|(id, kind)| {
                    (
                        u16::from(*kind),
                        Element::from((file.tree, Position::from(id))).span,
                    )
                }),
        );
        target.words.extend_from_slice(file.words);
        target.notes.extend_from_slice(file.notes.as_ref());
        target.visits.push(file.completeness);
    }
}

/// Own the source and the reader's output so all spelling lookups happen after timing.
pub(crate) struct SingleVisit<W> {
    /// Worker-bound numbered walker.
    walk: W,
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
impl<
    W: NumberedServicePort + 'static,
    F: FnOnce(BatchWalkFactory<ComponentKit>) -> Result<W, FixedNamesError>,
> ReplayCase<RecordingKit, (ComponentKit, F)> for NumberedReplay
{
    const OPERATION: OperationId = OperationId::new("language.walk");
    type Prepared = SingleVisit<W>;
    type Expected = (String, Vec<String>);
    type Output<'a> = (&'a SingleVisit<W>, Result<(), WalkError>);
    fn prepare(
        capture: &Capture,
        (kit, build): (ComponentKit, F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        SingleVisit::prepare(
            <Self as ReplayCase<RecordingKit, (ComponentKit, F)>>::OPERATION,
            capture,
            kit,
            build,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let request = WalkRequest {
            path: SourcePath::from(state.path.as_str()),
            file: FileId::from(0),
            source: ByteSlice::from(state.source.as_slice()),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        };
        let visit = VisitRequest {
            request,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            words: WordRequest::Wanted,
        };
        let result = crate::visit_fixture::visit(
            &mut state.walk.open_typed(),
            visit,
            &mut state.symbols,
            &mut state.observed,
        );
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

impl<W: NumberedServicePort> SingleVisit<W> {
    /// Prepare the first file with a selected worker clock.
    fn prepare(
        operation: OperationId,
        capture: &Capture,
        kit: ComponentKit,
        build: impl FnOnce(BatchWalkFactory<ComponentKit>) -> Result<W, FixedNamesError>,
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

        let walk = build(BatchWalkFactory::new(kit, HashMap::from([(0_u32, record)])))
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
impl<
    const NUMBERED_VISIT: bool,
    W: NumberedServicePort + 'static,
    F: FnOnce(BatchWalkFactory<ComponentKit>) -> Result<W, FixedNamesError>,
> ReplayCase<RecordingKit, (ComponentKit, F)> for VisitReplay<NUMBERED_VISIT>
{
    const OPERATION: OperationId = OperationId::new(if NUMBERED_VISIT {
        "language.numbered_visit"
    } else {
        "language.token_words"
    });
    type Prepared = SingleVisit<W>;
    type Expected = (String, Vec<String>);
    type Output<'a> = (&'a SingleVisit<W>, Result<(), WalkError>);
    fn prepare(
        capture: &Capture,
        (kit, build): (ComponentKit, F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        SingleVisit::prepare(
            <Self as ReplayCase<RecordingKit, (ComponentKit, F)>>::OPERATION,
            capture,
            kit,
            build,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        <NumberedReplay as ReplayCase<RecordingKit, (ComponentKit, F)>>::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <NumberedReplay as ReplayCase<RecordingKit, (ComponentKit, F)>>::verify(
            expected, actual, checks,
        );
    }
}

/// Freeze a linked grammar's base and observe the exact slots exposed to a real file visit.
pub(crate) struct VocabularyReplay<const REGISTER: bool = false>;
/// Slot zero is the empty symbol. Challenge a real spelling without shifting the slots.
#[derive(Eq, PartialEq)]
pub(crate) struct FrozenSlots(Vec<Vec<u8>>);

impl<const REGISTER: bool> Counterexample<VocabularyReplay<REGISTER>> for FrozenSlots {
    fn change(&mut self) -> Result<(), ReplayError> {
        let spelling = self
            .0
            .iter_mut()
            .find(|word| !word.is_empty())
            .ok_or_else(|| ReplayError::new("no frozen spelling to challenge"))?;
        Counterexample::<VocabularyReplay<REGISTER>>::change(spelling)
    }
}

impl<const REGISTER: bool, D: Dictionaries<Instruments = ComponentKit>, T: FileTrees>
    ReplayCase<RecordingKit, (ComponentKit, D, T)> for VocabularyReplay<REGISTER>
{
    const OPERATION: OperationId = OperationId::new(if REGISTER {
        "language.registrar.select"
    } else {
        "language.vocabulary.freeze"
    });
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

        let expected: Vec<_> = str::from_utf8(capture.file("base-words.capture")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .lines()
            .map(|line| line.as_bytes().to_vec())
            .collect();
        let factory = BatchWalkFactory::new(kit.clone(), HashMap::from([(0, record)]));
        Ok(Preparation {
            prepared: (factory, kit, dictionaries, trees, path, source),
            expected: FrozenSlots(expected),
        })
    }
    fn run(
        (factory, kit, dictionaries, trees, path, source): &mut Self::Prepared,
    ) -> Self::Output<'_> {
        let mut observed = LayerObservation {
            dictionaries: dictionaries.clone(),
            fact: None,
            named: None,
            independent: false,
        };
        let cells = ryo_relations::cells::factory::new(kit.clone());
        let workers = factory.clone().with_cells(cells.clone());
        // Measure publication alone here. The registrar case below checks the same
        // captured slots and isolation through both layers of a real file reader.
        if !REGISTER {
            let vocabulary = workers.worker().vocabulary();
            let checked = CheckedNames::try_from(vocabulary.fixed.0.as_slice())
                .map_err(|err| ReplayError::new(err.to_string()))?;
            let author = ryo_language::author::factory::new(dictionaries.clone(), kit.clone());
            let (frozen, policy) = author.freeze(checked);
            observed.dictionaries = policy.clone();
            observed.inspect(
                &mut policy.layer(&frozen),
                &policy.layer(&frozen),
                path.as_bytes(),
            );
            return Ok(observed);
        }
        let registrar = ryo_language::walk::concepts::registrar::factory::new(
            ryo_language::author::concepts::token_words::factory::new(
                author_fixture::table(),
                kit.clone(),
            ),
            trees.clone(),
            kit.clone(),
        );
        let walk = crate::numbering::new(
            workers,
            dictionaries.clone(),
            || registrar.symbol_table(),
            kit.clone(),
            registrar.trees().clone(),
            cells,
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        let request = WalkRequest {
            path: SourcePath::from(path.as_str()),
            file: FileId::from(0),
            source: ByteSlice::from(source.as_slice()),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        };
        let visit = VisitRequest {
            request,
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Wanted,
            words: WordRequest::Unwanted,
        };
        crate::visit_fixture::visit(
            &mut walk.open_typed(),
            visit,
            &mut Symbols::default(),
            &mut observed,
        )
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

/// Bind a batch consumer before replaying its file request.
fn visit_batch_reader<R, C>(
    reader: &mut R,
    req: VisitRequest<'_>,
    symbols: &mut Symbols,
    consumer: &mut C,
) -> Result<(), WalkError>
where
    R: NumberedReaderServicePort,
    C: NumberedConsumer,
{
    R::Session::from((reader, consumer)).visit(req, symbols)
}
/// Bind one recorded worker to its replay driver.
pub(crate) fn bind<I>(
    kit: I,
    workers: BatchWalkFactory<I>,
) -> Result<impl NumberedServicePort, FixedNamesError>
where
    I: Instruments,
{
    let token_kit = kit.clone();
    let cells = ryo_relations::cells::factory::new(kit.clone());
    crate::numbering::new(
        workers.with_cells(cells.clone()),
        crate::fixture_symbols::new(kit.clone()),
        move || {
            ryo_language::author::concepts::token_words::factory::new(
                author_fixture::table(),
                token_kit,
            )
        },
        kit.clone(),
        crate::fixture_trees::new(kit),
        cells,
    )
}
