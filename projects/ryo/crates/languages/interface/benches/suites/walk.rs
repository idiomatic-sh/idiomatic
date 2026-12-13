//! Replay and synthetic growth workloads for `walk`.

use crate::language_capture::{
    FixtureFile, LanguageFixture, check_operation_count, decode_capture,
};
use crate::store_table::{PreparedShape, Store, open_worker};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_language::{
    ByteSlice, Catalog as _, ColumnNumber, ColumnSet, Demand, FactAnswer, FactSource, FieldRequest,
    FileCompleteness, FileId, FileTree, LanguageNaming, NO_SYMBOL, NoteRequest, NumberedConsumer,
    NumberedFile, NumberedWalk, Position, Relation, SourcePath, Symbol, Symbols,
    SyntaxCompleteness, TreeRead as _, TypedReader as _, VisitRequest, WalkEngine as _, WalkError,
    WalkRequest, WordRequest,
};
use ryo_language::{
    Column, Count, DictionaryFactory, FillDispatch as _, FillService, TokenLinkColumn,
};
use ryo_language::{FileTreeFactory, FileTrees as _};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_table::{Shape, StoredRead as _, Tables as _};
use std::collections::HashMap;
use std::hint::black_box;

use crate::numbered_fake::BatchWalk;
use ryo_language::{
    HeapBytes, ParseMemory as _, ParseMemorySample, ParseMemoryService, ScratchShrinkSample,
};

/// Verify that this fixture rejects an omitted reset and permits reuse after reset.
fn check_fixture_reset_guard() -> Result<(), ReplayError> {
    use ryo_language::WalkScratch as _;
    let mut scratch = crate::numbered_fake::BatchScratch::default();
    if scratch.enter().is_err() || scratch.enter() != Err(WalkError::Library) {
        return Err(ReplayError::new("unguarded reuse of file scratch"));
    }
    scratch.reset_after_file();
    scratch
        .enter()
        .map_err(|error| ReplayError::new(format!("scratch was not released: {error}")))
}

/// Builds the 5-column shape matching `TokenLinkRow`.
fn token_link_shape() -> Shape {
    let cols: Vec<ryo_table::ShapeColumn> = ryo_language::CatalogService
        .columns(Relation::TokenLink)
        .iter()
        .map(|&column| ryo_table::ShapeColumn {
            name: <&str>::from(ryo_language::CatalogService.column_name(column))
                .to_owned()
                .into(),
            kind: ryo_language::CatalogService.kind(column),
        })
        .collect();
    Shape::from(cols)
}

/// `NumberedConsumer` filling `Relation::TokenLink` into a local pooled mock `TableFill`.
struct StoreWalkConsumer<'s, I> {
    /// Ties the consumer to the kit used by its typed reader.
    worker: std::marker::PhantomData<I>,
    /// Pooled worker store accepting filled columns.
    store: &'s mut Store<Off>,
    /// Prepared 5-column `token-link` shape.
    shape: &'s PreparedShape,
    /// Demand passed to `FactSource::fill`.
    demand: &'s Demand,
    /// Accumulated totals across the batch.
    observed: WalkObserved,
}

impl<I: Instruments> NumberedConsumer for StoreWalkConsumer<'_, I> {
    type Instruments = I;
    fn consume<F>(&mut self, file: NumberedFile<'_, I, F>, _symbols: &mut Symbols)
    where
        F: FactSource<Instruments = I>,
    {
        self.observed.files = self.observed.files.saturating_add(1_u64);
        let elems = u64::try_from(usize::from(file.tree.element_count())).unwrap_or(u64::MAX);
        self.observed.elements = self.observed.elements.saturating_add(elems);
        let non_empty = file.words.iter().filter(|&&word| word != NO_SYMBOL).count();
        self.observed.token_words = self
            .observed
            .token_words
            .saturating_add(u64::try_from(non_empty).unwrap_or(u64::MAX));

        let mut sink = self.store.write_filled(self.shape);
        let answer = file
            .facts
            .fill(Relation::TokenLink, self.demand, file.fact_words, &mut sink);
        if matches!(answer, FactAnswer::Answered(_))
            && let Ok(slot) = self.store.filled(sink)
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
pub(crate) struct WalkPrepared<I>
where
    I: Instruments,
{
    /// Constructed `NumberedWalk` bound to the replay's measuring kit.
    walk: NumberedWalk<BatchWalk<I>, I, DictionaryFactory<I>>,
    /// Worker factory for each replay tree.
    trees: FileTreeFactory<I>,
    /// Multi-file batch descriptors (`path`, `source`).
    inputs: Vec<(String, Vec<u8>)>,
}

/// Replay `WalkUseCase` + `NumberedWalk` single-parse visits across all four corpora.
pub(crate) struct WalkReplay;

impl<I: Instruments> ReplayCase<I> for WalkReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.visit_batch");
    type Prepared = WalkPrepared<I>;
    type Expected = WalkObserved;
    type Output<'a> = Result<WalkObserved, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_fixture_reset_guard()?;
        let fixture: LanguageFixture = decode_capture(capture)?;
        check_operation_count(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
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
        let walk = NumberedWalk::new(
            BatchWalk {
                files: files_map,
                fills: FillService::new(ryo_language::CatalogService, kit.clone()),
            },
            DictionaryFactory::new(kit.clone()),
            kit.clone(),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: WalkPrepared {
                walk,
                inputs,
                trees: FileTreeFactory::new(kit),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let trees = &state.trees;
        let walk = &state.walk;
        let projections_ok =
            walk.projections() == [Relation::SemanticSyntax, Relation::SemanticChild];
        let inputs = &state.inputs;
        let mut observed = std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    let mut store = open_worker(Off);
                    let shape = store.prepare(&token_link_shape());
                    let demand = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
                    let mut reader = walk.open_typed();
                    let mut tree = trees.empty();
                    let mut symbols = Symbols::default();
                    let mut consumer = StoreWalkConsumer {
                        worker: std::marker::PhantomData,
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
                                &mut tree,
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
    let Ok(walk) = NumberedWalk::new(
        BatchWalk {
            files: files_map,
            fills: FillService::new(ryo_language::CatalogService, Off),
        },
        DictionaryFactory::new(Off),
        Off,
    ) else {
        return;
    };
    let mut store = open_worker(Off);
    let shape = store.prepare(&token_link_shape());
    let demand = Demand::Columns(ColumnSet(Box::new([ColumnNumber::from(0_u32)])));
    let mut boxed_reader = walk.open();
    if let Some((first_path, first_source)) = inputs.first() {
        let mut probe_tree = FileTreeFactory::new(Off).empty();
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
            &mut probe_tree,
            &mut probe_symbols,
            &mut |file, _symbols| {
                visited_elements = usize::from(file.tree.element_count());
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
    let mut tree = FileTreeFactory::new(Off).empty();
    let mut symbols = Symbols::default();

    bencher.bench_local(|| {
        let mut consumer = StoreWalkConsumer {
            worker: std::marker::PhantomData,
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
                &mut tree,
                &mut symbols,
                &mut consumer,
            );
            assert_eq!(result, Ok(()), "failed synthetic visit of {path}");
        }
        let _observed = black_box(consumer.observed);
    });
}

use ryo_language::{SymbolTable as _, SymbolTableService, SymbolText};
use ryo_replay::{ComponentKit, RecordingKit};

/// Owned observation buffers reserved before the numbered reader runs.
#[derive(Default)]
struct NumberedObservation {
    /// One entry per tree element, including the no-symbol slots.
    words: Vec<Symbol>,
    /// The requested per-file project notes.
    notes: Vec<u8>,
    /// Completion status for each consumer visit.
    visits: Vec<FileCompleteness>,
}

impl NumberedConsumer for NumberedObservation {
    type Instruments = ComponentKit;
    fn consume<F>(&mut self, file: NumberedFile<'_, ComponentKit, F>, _symbols: &mut Symbols)
    where
        F: FactSource<Instruments = ComponentKit>,
    {
        self.words.extend_from_slice(file.words);
        self.notes
            .extend_from_slice(<&[u8]>::from(file.notes.as_slice()));
        self.visits.push(file.completeness);
    }
}

/// Own the source and the reader's output so all spelling lookups happen after timing.
pub(crate) struct SingleVisit {
    /// Worker-bound numbered walker.
    walk: NumberedWalk<BatchWalk<ComponentKit>, ComponentKit, DictionaryFactory<ComponentKit>>,
    /// Path supplied to the walk.
    path: String,
    /// File bytes that token extents address.
    source: Vec<u8>,
    /// Tree receiving the captured event stream.
    tree: FileTree<ComponentKit>,
    /// File-local symbol table for resolving observed spellings.
    symbols: Symbols,
    /// Outputs captured by the consumer.
    observed: NumberedObservation,
}

/// Replay the first file's complete numbered tree and word sequence.
pub(crate) struct NumberedReplay;
impl ReplayCase<RecordingKit> for NumberedReplay {
    const OPERATION: OperationId = OperationId::new("language.walk");
    type Prepared = SingleVisit;
    type Expected = (String, Vec<String>);
    type Output<'a> = (&'a SingleVisit, Result<(), WalkError>);
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        SingleVisit::prepare(Self::OPERATION, capture, &kit)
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
        let result = state.walk.open_typed().visit(
            visit,
            &mut state.tree,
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
                if index >= usize::from(file.tree.element_count()) {
                    return Err(ReplayError::new("word vector exceeds element count"));
                }
                let at = Position::from(
                    u32::try_from(index).map_err(|error| ReplayError::new(error.to_string()))?,
                );
                let kind = u16::from(file.tree.kind_of(at));
                let span = file.tree.span_of(at);
                let spelling = if word == NO_SYMBOL {
                    "-".to_owned()
                } else {
                    let SymbolText::Text(text) =
                        SymbolTableService.text_of(&file.symbols, source, word)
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
                usize::from(file.tree.element_count()) == expected.1.len()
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

impl SingleVisit {
    /// Prepare the first file with a selected worker clock.
    fn prepare(
        operation: OperationId,
        capture: &Capture,
        kit: &RecordingKit,
    ) -> Result<Preparation<Self, (String, Vec<String>)>, ReplayError> {
        check_operation_count(capture, operation, 1)?;
        let record = decode_capture(capture)?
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
        let kit = kit.at_point(operation.into());
        let walk = NumberedWalk::new(
            BatchWalk {
                files: HashMap::from([(0_u32, record)]),
                fills: FillService::new(ryo_language::CatalogService, kit.clone()),
            },
            DictionaryFactory::new(kit.clone()),
            kit.clone(),
        )
        .map_err(|error| ReplayError::new(error.to_string()))?;
        let observed = NumberedObservation {
            words: Vec::with_capacity(elements.len()),
            notes: Vec::with_capacity(notes.len()),
            visits: Vec::with_capacity(1),
        };
        Ok(Preparation {
            prepared: SingleVisit {
                walk,
                path,
                source,
                tree: FileTreeFactory::new(kit.clone()).empty(),
                symbols: Symbols::default(),
                observed,
            },
            expected: (notes, elements),
        })
    }
}

/// Attribute the same typed visit to its spelling interner.
pub(crate) struct TokenWordsReplay;
impl ReplayCase<RecordingKit> for TokenWordsReplay {
    const OPERATION: OperationId = OperationId::new("language.token_words");
    type Prepared = SingleVisit;
    type Expected = (String, Vec<String>);
    type Output<'a> = (&'a SingleVisit, Result<(), WalkError>);
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        SingleVisit::prepare(Self::OPERATION, capture, &kit)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        NumberedReplay::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        NumberedReplay::verify(expected, actual, checks);
    }
}

/// Freeze a linked grammar's base and observe the exact slots exposed to a real file visit.
pub(crate) struct VocabularyReplay;
/// Slot zero is the empty symbol. Challenge a real spelling without shifting the slots.
#[derive(Eq, PartialEq)]
pub(crate) struct FrozenSlots(Vec<Vec<u8>>);

impl ryo_replay::Counterexample<VocabularyReplay> for FrozenSlots {
    fn change(&mut self) -> Result<(), ReplayError> {
        let spelling = self
            .0
            .iter_mut()
            .find(|word| !word.is_empty())
            .ok_or_else(|| ReplayError::new("no frozen spelling to challenge"))?;
        ryo_replay::Counterexample::<VocabularyReplay>::change(spelling)
    }
}

impl ReplayCase<RecordingKit> for VocabularyReplay {
    const OPERATION: OperationId = OperationId::new("language.vocabulary.freeze");
    type Prepared = (HashMap<u32, FixtureFile>, ComponentKit, String, Vec<u8>);
    type Expected = FrozenSlots;
    type Output<'a> = Result<crate::numbered_fake::LayerObservation, ReplayError>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let record = decode_capture(capture)?
            .files
            .into_iter()
            .next()
            .ok_or_else(|| ReplayError::new("missing vocabulary input"))?;
        let path = record.path.clone();
        let source = record.source.clone();
        let kit = kit.at_point("language.vocabulary.freeze");
        let expected = str::from_utf8(capture.file("base-words.capture")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .lines()
            .map(|line| line.as_bytes().to_vec())
            .collect();
        Ok(Preparation {
            prepared: (HashMap::from([(0, record)]), kit, path, source),
            expected: FrozenSlots(expected),
        })
    }
    fn run((files, kit, path, source): &mut Self::Prepared) -> Self::Output<'_> {
        let walk = NumberedWalk::new(
            BatchWalk {
                files: std::mem::take(files),
                fills: FillService::new(ryo_language::CatalogService, kit.clone()),
            },
            DictionaryFactory::new(kit.clone()),
            kit.clone(),
        )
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
        let mut observed = crate::numbered_fake::LayerObservation::default();
        walk.open_typed()
            .visit(
                visit,
                &mut FileTreeFactory::new(kit.clone()).empty(),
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

impl ryo_replay::Counterexample<WalkReplay> for WalkObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        ryo_replay::Counterexample::<WalkReplay>::change(&mut self.token_words)
    }
}

impl crate::walk_requests::ParseMemoryReplay {
    /// Measure one prepared sample through the production walk service.
    pub(crate) fn measure(
        (linked, source, ceiling, peaks, kit): &mut <Self as ReplayCase<RecordingKit>>::Prepared,
    ) -> <Self as ReplayCase<RecordingKit>>::Output<'_> {
        let mut calls = 0_usize;
        let result = ParseMemoryService::new(FileTreeFactory::new(kit.clone()), kit)
            .check_multiplier(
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

impl crate::walk_requests::ScratchReplay {
    /// Measure one prepared sample through the production walk service.
    pub(crate) fn measure(
        (linked, large, tiny, limit, live, kit): &mut <Self as ReplayCase<RecordingKit>>::Prepared,
    ) -> <Self as ReplayCase<RecordingKit>>::Output<'_> {
        let mut calls = 0_usize;
        let result = ParseMemoryService::new(FileTreeFactory::new(kit.clone()), kit)
            .check_scratch_high_water_shrink(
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

/// Select one typed arm in the supplied declaration order without invoking a provider.
pub(crate) struct KeyReplay;
impl ReplayCase<RecordingKit> for KeyReplay {
    const OPERATION: OperationId = OperationId::new("language.walk.match_key");
    type Prepared = (
        [Column; 2],
        Column,
        FillService<ComponentKit, ryo_language::CatalogService>,
    );
    type Expected = usize;
    type Output<'a> = Count;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let column = |name: &str| match name {
            "source" => Ok(Column::TokenLink(TokenLinkColumn::Source)),
            "target" => Ok(Column::TokenLink(TokenLinkColumn::Target)),
            _ => Err(ReplayError::new(format!("unknown token-link key {name}"))),
        };
        let request = str::from_utf8(capture.file("columns.txt")?)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let [first, second, requested]: [&str; 3] = request
            .split_whitespace()
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|tokens: Vec<_>| {
                ReplayError::new(format!("expected two arms and a request, got {tokens:?}"))
            })?;
        let expected = str::from_utf8(capture.file("expected.txt")?)
            .map_err(|err| ReplayError::new(err.to_string()))?
            .trim()
            .parse::<usize>()
            .map_err(|err| ReplayError::new(err.to_string()))?;
        Ok(Preparation {
            prepared: (
                [column(first)?, column(second)?],
                column(requested)?,
                FillService::new(
                    ryo_language::CatalogService,
                    kit.at_point("ryo_language::walk::service::FillKeyService.key_ordinal"),
                ),
            ),
            expected,
        })
    }

    fn run((declared, requested, selector): &mut Self::Prepared) -> Self::Output<'_> {
        selector.key_ordinal(declared, *requested)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "key-ordinal",
            (usize::from(actual) == *expected)
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!("expected arm {expected}, observed {actual:?}"))
                }),
        );
    }
}
