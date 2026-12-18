//! Replay and synthetic growth workloads for [`ryo_engine::screen::interface::ScreenServicePort`].
use crate::corpus::{Branch, FixtureFile};
use crate::fake_store::{Store, TestReader as FakeReader, TestTable};
use crate::workers;
use crate::{corpus, programs, screening, walk};
use divan::Bencher;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};

use ryo_engine::screen::concepts::clauses::interface::ClausesServicePort;
use ryo_engine::screen::concepts::exact::types::{LocationColumn, Proof};
use ryo_engine::screen::concepts::fact_words::interface::FactWordsServicePort;
use ryo_engine::screen::concepts::probe::interface::{
    ProbeServicePort, ProbeSessionServicePort as _,
};
use ryo_engine::screen::concepts::witness_run::interface::WitnessRunServicePort;
use ryo_engine::screen::concepts::{clauses, fact_words, probe, witness_run, word_patterns};
use ryo_engine::screen::interface::{
    ScreenCleanupServicePort as _, ScreenFileServicePort, ScreenPreparationServicePort as _,
    ScreenServicePort, ScreenSessionServicePort as _,
};
use ryo_engine::screen::types::{
    Completeness, DomainDemand, Facts, LocatedNodesIter, NodeSet, Occupancy, ParseRecovery,
    PositionWords, ProjectionCoverage, RootColumnsIter, RowsKnown, ScreenDemand, ScreenPlan,
    ScreenRequirements, ScreenResults, ScreenScratch, ScreenTarget, ScreenText, ScreenWord,
    Screens, Verdict,
};
use ryo_language::author::types::{ByteSlice, SourcePath};
use ryo_language::connection::concepts::source_words::interface::SourceWordsServicePort;
use ryo_operators::prepare::types::{FrontierPlace, RuleOrdinal};
use ryo_plan::lower::types::{BindingNumber, BindingSlice, WorkerRule};
use ryo_programs::bind::interface::BindServicePort as _;
use ryo_programs::bind::types::{BindLanguage, BindRequest, BoundPrograms, TreeNeed};
use ryo_programs::load::types::{ProgramSymbolsView, Programs};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{TextBytes, TextCount, TextId, TextLookup};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, Count, Position, RowNumber};
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{
    Element, ElementForm, FileColumns, FileSummary, KindsPresent, Presence,
};
use ryo_tree::trees::interface::TreesServicePort;
use std::borrow::Cow;
use std::hint;

/// Worker store type used by screen benchmarks.
type BenchStore = Store;
/// Worker table type used by screen benchmarks.
type BenchTable = TestTable;

/// Pre-built per-file `(path, source, tree, parse, words, functions, token_links)`.
struct PreparedFile<R>(
    String,
    Vec<u8>,
    R,
    ParseRecovery,
    Vec<TextId>,
    BenchTable,
    BenchTable,
);
/// Borrowed [`ScreenFileServicePort`] view `(file, store, dict, empty_table)`.
struct CorpusScreenFile<'a, O, R>(
    &'a PreparedFile<R>,
    &'a BenchStore,
    &'a Dictionary,
    &'a BenchTable,
    &'a O,
);

impl<R: TreeReadServicePort, O: Words<Instruments = Off>> ScreenFileServicePort
    for CorpusScreenFile<'_, O, R>
{
    type Reader<'r>
        = FakeReader<'r>
    where
        Self: 'r;
    fn tree(&self) -> &FileColumns {
        self.0.2.as_ref()
    }
    fn intersects(&self, kinds: &KindsPresent) -> Presence {
        self.0.2.intersects(kinds)
    }
    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(self.0.1.as_slice())
    }
    fn path(&self) -> SourcePath<'_> {
        SourcePath::from(self.0.0.as_str())
    }
    fn parse(&self) -> ParseRecovery {
        self.0.3
    }
    fn words(&self) -> PositionWords<'_> {
        PositionWords::Projected(&self.0.4)
    }
    fn complete(&self) -> Completeness {
        let full = ProjectionCoverage::Complete;
        Completeness {
            kinds: full,
            fields: full,
            words: full,
        }
    }
    fn read_in_part(&self) -> Cow<'_, [Relation]> {
        Cow::Borrowed(&[])
    }
    fn rows_known(&self, relation: Relation) -> RowsKnown {
        let rows = if relation == Relation::Function {
            usize::from(self.1.read(&self.0.5).rows())
        } else if relation == Relation::TokenLink {
            usize::from(self.1.read(&self.0.6).rows())
        } else {
            0_usize
        };
        if rows > 0_usize {
            RowsKnown::Rows
        } else {
            RowsKnown::NoRows
        }
    }
    fn facts(&self, relation: Relation) -> Facts<Self::Reader<'_>> {
        let table = if relation == Relation::Function {
            &self.0.5
        } else if relation == Relation::TokenLink {
            &self.0.6
        } else {
            self.3
        };
        Facts::Rows(self.1.read(table))
    }
    fn word_column(
        &self,
        relation: Relation,
        column: ColumnNumber,
    ) -> Facts<impl Iterator<Item = ScreenWord<'_>>> {
        let reader = match self.facts(relation) {
            Facts::Unknown => return Facts::Unknown,
            Facts::Rows(reader) => reader,
        };
        let rows = usize::from(reader.rows());
        if usize::try_from(u32::from(column)).unwrap_or(usize::MAX) >= usize::from(reader.width())
            || reader.kind(column) != CellKind::Symbol
        {
            return Facts::Unknown;
        }
        let cursor = reader.into_column(column);
        Facts::Rows((0..rows).map(move |idx| {
            let Ok(index) = u32::try_from(idx) else {
                return ScreenWord::Unknown;
            };
            let row = RowNumber::from(index);
            let Ok(raw) = u32::try_from(u64::from(cursor.at(row))) else {
                return ScreenWord::Unknown;
            };
            ScreenWord::Known(TextId::from(raw))
        }))
    }
    fn word_text(&self, word: TextId) -> ScreenText<'_> {
        ScreenText::Direct(self.4.text(self.2, word).into())
    }
    fn field_words(&self) -> &[CellWord] {
        &[]
    }
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        self.4.find(self.2, spelling)
    }
    fn projection_domain(&self, _: BindingNumber, _: FrontierPlace) -> DomainDemand {
        DomainDemand::Unneeded
    }
}

/// Builds one [`PreparedFile`] from a decoded [`FixtureFile`].
fn prepare_file<R>(
    mut tree: R,
    words_service: &impl Words<Instruments = Off>,
    idx: u32,
    file: &FixtureFile,
    store: &mut BenchStore,
    [fn_shape, link_shape]: [&Shape; 2],
    dict: &mut Dictionary,
) -> Result<PreparedFile<R>, ReplayError>
where
    R: TreeReadServicePort,
{
    let writer = tree.writer(Count::from(512));
    corpus::write_file_tree(writer, &file.events);
    if writer.finished().kind_codes().is_empty() {
        return Err(ReplayError::new(
            "prepared screen file tree finished without kind codes",
        ));
    }
    let parse = if file.events.iter().any(|ev| ev.0 == 4) {
        ParseRecovery::Recovered
    } else {
        ParseRecovery::Whole
    };
    let (count, empty_id) = (
        usize::from(FileSummary::from(tree.as_ref()).elements),
        words_service.intern(dict, TextBytes::from(b"".as_slice())),
    );
    let mut words = Vec::with_capacity(count);
    for pos_idx in 0_usize..count {
        let pos = Position::from(u32::try_from(pos_idx).unwrap_or(u32::MAX));
        let span = Element::from((tree.as_ref(), pos)).span;
        let (st, en) = (
            usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX),
            usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX),
        );
        let word = if tree.lookup().form_of(tree.as_ref(), pos) == ElementForm::Token && st < en {
            file.source.get(st..en).map_or(empty_id, |slice| {
                words_service.intern(dict, TextBytes::from(slice))
            })
        } else {
            empty_id
        };
        words.push(word);
    }
    let funcs = walk::fill_functions(
        FileId::from(idx),
        Some(tree.as_ref()),
        &file.source,
        store,
        fn_shape,
        dict,
    )?;
    let links = walk::fill_token_links(FileId::from(idx), &file.links, store, link_shape, dict)?;
    Ok(PreparedFile(
        file.path.clone(),
        file.source.clone(),
        tree,
        parse,
        words,
        funcs,
        links,
    ))
}

/// Observed totals `(files, run, skip, exact, asked_first)` from one [`ScreenReplay`] run.
#[derive(Default, Eq, PartialEq)]
pub(crate) struct ScreenObserved([u64; 5], Vec<[Verdict; 2]>, Vec<Relation>);

impl<Owner: ?Sized> Counterexample<Owner> for ScreenObserved {
    fn change(&mut self) -> Result<(), ReplayError> {
        let verdicts = self
            .1
            .first_mut()
            .ok_or_else(|| ReplayError::new("empty screening reference"))?;
        verdicts[0] = match verdicts[0] {
            Verdict::Skip => Verdict::Run,
            Verdict::Absent | Verdict::DeferredEmpty | Verdict::ExactCandidate | Verdict::Run => {
                Verdict::Skip
            }
        };
        Ok(())
    }
}

/// Prepared state `(service, programs, bound, store, dict, empty_table, files)` for `ScreenReplay`.
pub(crate) struct ScreenPrepared<S, O: Words<Instruments = Off>, R>(
    S,
    Programs,
    BoundPrograms,
    BenchStore,
    Dictionary,
    BenchTable,
    Vec<PreparedFile<R>>,
    O,
);

/// Shared setup helper creating `Programs`, `BoundPrograms`, store, dictionary, and files.
fn build_screen_state<O, T, S>(
    present: &str,
    raw: &[FixtureFile],
    kit: (S, O, T),
) -> Result<ScreenPrepared<S, O, T::File>, ReplayError>
where
    S: ScreenServicePort + 'static,
    T: TreesServicePort,
    O: Words<Instruments = Off>,
{
    let (screen, unmeasured, trees) = kit;
    let programs = programs::build_engine_programs(present);
    let mut dict = unmeasured.seeded(ProgramSymbolsView::from(&programs).0);
    let linked = screening::bench_linked_language();
    let workers = [0_u32, 1].map(|ord| WorkerRule {
        rule: RuleOrdinal::from(ord),
        given: Vec::new(),
        binding: BindingNumber(Count::from(usize::try_from(ord).unwrap_or(0))),
        slice: BindingSlice::Ordinary,
    });
    let bound = screening::build_binder(unmeasured.clone(), unmeasured.clone()).bind(
        &programs,
        BindRequest {
            language: BindLanguage::Claimed(&linked),
            bindings: &workers,
            kind_words: &[],
        },
        &mut dict,
    );
    let stores = Store::default();
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let fn_shape = store.prepare(&corpus::relation_shape(Relation::Function));
    let link_shape = store.prepare(&corpus::relation_shape(Relation::TokenLink));
    let empty_table =
        walk::fill_token_links(FileId::from(0), &[], &mut store, &link_shape, &mut dict)?;
    let files = raw
        .iter()
        .enumerate()
        .map(|(idx, file)| {
            prepare_file(
                trees.empty(),
                &unmeasured,
                u32::try_from(idx).unwrap_or(u32::MAX),
                file,
                &mut store,
                [&fn_shape, &link_shape],
                &mut dict,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    screening::verify_exact_analysis(&screening::build_exact_service(Off), &programs, &bound)?;

    Ok(ScreenPrepared(
        screen,
        programs,
        bound,
        store,
        dict,
        empty_table,
        files,
        unmeasured,
    ))
}

/// Exercise the worker's result views on a known three-token file outside the timed pass.
/// Nodes 0 and 1 precede tokens 2, 3 and 4. Only token 2 spells "target".
fn verify_screen_views() -> Result<(), ReplayError> {
    let mut state = build_screen_state(
        "target",
        &[corpus::synthetic_file(0, "target")],
        screening::bind_screen(workers::bind(Off)),
    )?;
    let (kinds, fields) = screening::screen_vocab();
    let lang = screening::bench_screen_language(&kinds, &fields);
    let bindings = [BindingNumber(Count::from(0)), BindingNumber(Count::from(1))];
    let screens = prepare_screens_with(&state.0, &corpus::ALL_IDENTIFIERS).prepare_screens(
        &state.1,
        &ScreenRequirements::for_programs(&state.1),
        &state.2,
        &[RuleOrdinal::from(0), RuleOrdinal::from(1)],
        ScreenTarget::Claimed(&lang),
        &mut state.4,
    );
    let columns = [
        LocationColumn::Node,
        LocationColumn::File,
        LocationColumn::Span,
    ];
    if ScreenPlan::from(&screens).requirement_programs != Count::from(2_usize)
        || ScreenPlan::from(&screens).certified_roots != Count::from(2_usize)
        || bindings.iter().any(|&binding| {
            ScreenDemand::from((&screens, binding)).tree_needs != [TreeNeed::Words]
                || !RootColumnsIter::from((&screens, binding))
                    .eq([Proof::Proven(columns.as_slice())])
        })
    {
        return Err(ReplayError::new(format!(
            "unexpected function plans {:?} {:?} {:?} {:?}",
            ScreenPlan::from(&screens).requirement_programs,
            ScreenPlan::from(&screens).certified_roots,
            bindings.map(|binding| ScreenDemand::from((&screens, binding)).tree_needs),
            bindings.map(|binding| RootColumnsIter::from((&screens, binding)).collect::<Vec<_>>())
        )));
    }
    let file = state
        .6
        .first()
        .ok_or_else(|| ReplayError::new("missing three-token file"))?;
    let view = CorpusScreenFile(file, &state.3, &state.4, &state.5, &state.7);
    screening::verify_corpus_file(&view)?;
    // A known skip is final. An unknown binding survives without witness work.
    let mut guarded = [Verdict::Skip, Verdict::ExactCandidate];
    let unknown = BindingNumber(Count::from(2_usize));
    let mut probe_scratch = ScreenScratch::default();
    let survivors = probe_session(&probe::factory::new(Off), &view, &mut probe_scratch).resolve(
        &screens,
        &[bindings[0], unknown],
        &mut guarded,
    );
    if survivors != Count::from(1_usize) || guarded != [Verdict::Skip, Verdict::Run] {
        return Err(ReplayError::new(
            "row guards changed a skip or lost an unknown binding",
        ));
    }
    verify_screen_instruments()?;
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run; 2];
    {
        let mut pass = session(&state.0, &view, &mut scratch);
        pass.contents(&screens, &bindings, &mut verdicts);
        pass.checks(&screens, &bindings, &mut verdicts);
    }
    if verdicts != [Verdict::ExactCandidate; 2]
        || ScreenResults::from(&scratch).distinct_pairs != Count::from(2_usize)
        || ScreenResults::from(&scratch).literal_positions != Count::from(0_usize)
    {
        return Err(ReplayError::new(format!(
            "unexpected witness pass {:?} {:?} {:?}",
            verdicts,
            ScreenResults::from(&scratch).distinct_pairs,
            ScreenResults::from(&scratch).literal_positions
        )));
    }
    check_located_bindings(
        &scratch,
        &screens,
        &bindings,
        columns,
        file.2.as_ref(),
        &file.0,
    )?;
    verify_cleanup(
        &state.0,
        &mut scratch,
        state.7.count(state.7.base(&state.4)),
        &screens,
        &bindings,
    )
}

/// Checks certified node locations for each binding in [`verify_screen_views`].
fn check_located_bindings(
    scratch: &ScreenScratch,
    screens: &Screens,
    bindings: &[BindingNumber; 2],
    columns: [LocationColumn; 3],
    tree: &FileColumns,
    path: &str,
) -> Result<(), ReplayError> {
    for (binding, positions) in bindings
        .iter()
        .copied()
        .zip([&[2_u32, 3, 4][..], &[2_u32][..]])
    {
        let mut locations = LocatedNodesIter::from((scratch, screens, binding));
        let first = locations
            .next()
            .ok_or_else(|| ReplayError::new("missing certified location"))?;
        let first_cols: &[LocationColumn] = first.into();
        let first_nodes = NodeSet::from(first);
        if locations.next().is_some()
            || first_cols != columns
            || Occupancy::from(&first_nodes) != Occupancy::Occupied
            || !first_nodes
                .into_iter()
                .eq(positions.iter().copied().map(Position::from))
        {
            return Err(ReplayError::new(format!(
                "incorrect locations for {binding:?}"
            )));
        }
        if binding == bindings[0] {
            screening::publish_certified_screen_locations(first, tree, path)?;
        }
    }
    Ok(())
}

/// Checks instrument accessors across screen, clauses, probe, fact-words, and witness-run policies.
fn verify_screen_instruments() -> Result<(), ReplayError> {
    let screen = screening::build_screen_service(
        crate::worker::dictionaries(Recorder::default()),
        Recorder::default(),
        screening::build_exact_service(Recorder::default()),
    );
    let clause_policy = clauses::factory::new(Recorder::default());
    let probe_policy = probe::factory::new(Recorder::default());
    let fact_policy = fact_words::factory::new(
        word_patterns::factory::new(crate::graph::compare(Off), Off),
        Recorder::default(),
    );
    let witness_policy = witness_run::factory::new(
        probe::factory::new(Off),
        fact_words::factory::new(
            word_patterns::factory::new(crate::graph::compare(Off), Off),
            Off,
        ),
        Recorder::default(),
    );
    let point = instrumentation::point_literal(b"bench.instruments_check");
    for (kit, label) in [
        (ScreenServicePort::instruments(&screen), "ScreenServicePort"),
        (
            ClausesServicePort::instruments(&clause_policy),
            "ClausesServicePort",
        ),
        (
            ProbeServicePort::instruments(&probe_policy),
            "ProbeServicePort",
        ),
        (
            FactWordsServicePort::instruments(&fact_policy),
            "FactWordsServicePort",
        ),
        (
            WitnessRunServicePort::instruments(&witness_policy),
            "WitnessRunServicePort",
        ),
    ] {
        workers::verify_recorded_span(kit, point, "bench.instruments_check", label)?;
    }
    Ok(())
}

/// Releasing a file must invalidate all its located nodes.
fn verify_cleanup(
    screen: &impl ScreenServicePort,
    scratch: &mut ScreenScratch,
    base_count: TextCount,
    screens: &Screens,
    bindings: &[BindingNumber],
) -> Result<(), ReplayError> {
    finish_file(screen, scratch, base_count);
    if bindings.iter().any(|&binding| {
        LocatedNodesIter::from((&*scratch, screens, binding))
            .next()
            .is_some()
    }) {
        return Err(ReplayError::new(
            "screening retained the preceding file's witness state",
        ));
    }
    Ok(())
}
/// Release state before the worker receives another file.
fn finish_file<S>(screen: &S, scratch: &mut ScreenScratch, base_count: TextCount)
where
    S: ScreenServicePort,
{
    let mut cleanup = S::Cleanup::from((screen, scratch));
    cleanup.clear_ephemeral_words(base_count);
    cleanup.end_file_and_shrink();
}

/// Executes `prepare_screens` plus per-file `contents` and `checks`, optionally inside `bencher`.
fn run_screen_pass<S, O, R>(
    state: &mut ScreenPrepared<S, O, R>,
    bencher: Option<Bencher<'_, '_>>,
) -> ScreenObserved
where
    S: ScreenServicePort + 'static,
    R: TreeReadServicePort,
    O: Words<Instruments = Off>,
{
    let (kinds, fields) = screening::screen_vocab();
    let (lang, reqs) = (
        screening::bench_screen_language(&kinds, &fields),
        ScreenRequirements::for_programs(&state.1),
    );
    let (admitted, bindings) = (
        [RuleOrdinal::from(0), RuleOrdinal::from(1)],
        [BindingNumber(Count::from(0)), BindingNumber(Count::from(1))],
    );
    let screens = S::Preparation::from((&state.0, &corpus::ALL_IDENTIFIERS)).prepare_screens(
        &state.1,
        &reqs,
        &state.2,
        &admitted,
        ScreenTarget::Claimed(&lang),
        &mut state.4,
    );
    let mut scratch = ScreenScratch::default();
    let retain = bencher.is_none();
    let base_count = state.7.count(state.7.base(&state.4));
    let mut pass_once = || {
        let mut decisions = Vec::new();
        let mut obs = [
            0_u64,
            0,
            0,
            0,
            u64::try_from(ScreenPlan::from(&screens).asked_first.len()).unwrap_or(u64::MAX),
        ];
        for file in &state.6 {
            let mut verdicts = [Verdict::Run; 2];
            let view = CorpusScreenFile(file, &state.3, &state.4, &state.5, &state.7);
            {
                let mut pass = session(&state.0, &view, &mut scratch);
                pass.contents(&screens, &bindings, &mut verdicts);
                pass.checks(&screens, &bindings, &mut verdicts);
            }
            finish_file(&state.0, &mut scratch, base_count);
            obs[0] = obs[0].saturating_add(1);
            if retain {
                decisions.push(verdicts);
            }
            for verdict in verdicts {
                match verdict {
                    Verdict::Run => obs[1] = obs[1].saturating_add(1),
                    Verdict::Skip => obs[2] = obs[2].saturating_add(1),
                    Verdict::ExactCandidate => obs[3] = obs[3].saturating_add(1),
                    Verdict::Absent | Verdict::DeferredEmpty => {}
                }
            }
        }
        ScreenObserved(
            obs,
            decisions,
            if retain {
                ScreenPlan::from(&screens).asked_first.to_vec()
            } else {
                Vec::new()
            },
        )
    };
    if let Some(bench) = bencher {
        bench.bench_local(|| hint::black_box(pass_once()));
        ScreenObserved::default()
    } else {
        pass_once()
    }
}

/// Replay `ScreenServicePort` (`prepare_screens`, `contents`, `checks`) across the four corpora.
pub(crate) struct ScreenReplay;
impl<I, O: Words<Instruments = Off>, T: TreesServicePort, S: ScreenServicePort + 'static>
    ReplayCase<I, (S, O, T)> for ScreenReplay
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("engine.screen.contents_and_checks");
    type Prepared = ScreenPrepared<S, O, T::File>;
    type Expected = ScreenObserved;
    type Output<'a>
        = ScreenObserved
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: (S, O, T),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = corpus::decode_capture(capture)?;
        corpus::check_ops(
            capture,
            <Self as ReplayCase<I, (S, O, T)>>::OPERATION,
            fixture.files.len(),
        )?;
        verify_screen_views()?;
        let exp = fixture.expected;
        let mut decisions = Vec::with_capacity(fixture.files.len());
        for (ordinal, file) in fixture.files.iter().enumerate() {
            let rows = corpus::expected_rows(file, ordinal, fixture.present_word.as_bytes())?;
            decisions.push(if file.events.iter().any(|event| event.0 == 4) {
                [Verdict::Run; 2]
            } else {
                [&rows[0], &rows[1]].map(|binding| {
                    if binding.is_empty() {
                        Verdict::Skip
                    } else {
                        Verdict::ExactCandidate
                    }
                })
            });
        }
        Ok(Preparation {
            prepared: build_screen_state(&fixture.present_word, &fixture.files, kit)?,
            expected: ScreenObserved(
                [exp[0], exp[1], exp[2], exp[3], exp[4]],
                decisions,
                vec![Relation::Function],
            ),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_screen_pass(state, None)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        const NAMES: [&str; 5] = [
            "screen-files",
            "screen-verdict-run",
            "screen-verdict-skip",
            "screen-verdict-exact",
            "screen-asked-first",
        ];
        corpus::check_all(checks, &NAMES, &expected.0, &actual.0);
        checks.check(
            "screen-binding-verdicts",
            (expected.1 == actual.1)
                .then_some(())
                .ok_or_else(|| ReplayError::new("per-file binding verdict mismatch")),
        );
        checks.check(
            "screen-first-relation",
            (expected.2 == actual.2)
                .then_some(())
                .ok_or_else(|| ReplayError::new("expected function as the first relation")),
        );
    }
}

/// Divan growth workload timing `ScreenServicePort` contents and witness checks across `count` files.
pub(crate) fn contents_and_checks(bencher: Bencher<'_, '_>, count: u32) {
    let raw: Vec<FixtureFile> = (0_u32..count)
        .map(|idx| corpus::synthetic_file(idx, "target"))
        .collect();
    if let Ok(mut state) =
        build_screen_state("target", &raw, screening::bind_screen(workers::bind(Off)))
    {
        assert_eq!(
            run_screen_pass(&mut state, Some(bencher)).0,
            [0_u64; 5],
            "timed screen pass must return default sentinel"
        );
    }
}

/// Prepared screen component shared by the cold and recovered branches.
type BranchPreparation<S, O, R> =
    Result<Preparation<ScreenPrepared<S, O, R>, ScreenObserved>, ReplayError>;

/// Independent single-file decisions for a literal match, a miss, or recovered syntax.
pub(crate) fn branch_case<O, T, S>(
    capture: &Capture,
    kit: (S, O, T),
    branch: Branch,
) -> BranchPreparation<S, O, T::File>
where
    S: ScreenServicePort + 'static,
    T: TreesServicePort,
    O: Words<Instruments = Off>,
{
    verify_screen_views()?;
    let (word, file) = corpus::select_file(capture, branch)?;
    let (counts, verdicts) = match branch {
        Branch::Match => ([1, 0, 0, 2, 1], [Verdict::ExactCandidate; 2]),
        Branch::Miss => ([1, 0, 1, 1, 1], [Verdict::ExactCandidate, Verdict::Skip]),
        Branch::Recovered => ([1, 2, 0, 0, 1], [Verdict::Run; 2]),
    };
    Ok(Preparation {
        prepared: build_screen_state(&word, &[file], kit)?,
        expected: ScreenObserved(counts, vec![verdicts], vec![Relation::Function]),
    })
}

/// Borrow the selected guard for this fixture.
fn probe_session<'a, S, F>(
    owner: &'a S,
    file: &'a F,
    buffers: &'a mut ScreenScratch,
) -> S::Session<'a, F>
where
    S: ProbeServicePort,
    F: ScreenFileServicePort,
{
    S::Session::from((owner, file, buffers))
}
/// Bind the fixture without changing worker selection.
fn session<'a, S, F>(owner: &'a S, file: &'a F, buffers: &'a mut ScreenScratch) -> S::Session<'a, F>
where
    S: ScreenServicePort,
    F: ScreenFileServicePort,
{
    S::Session::from((owner, file, buffers))
}

/// Bind an identifier classifier to the selected screening owner before preparing screens.
fn prepare_screens_with<'a, S, W>(owner: &'a S, classifier: &'a W) -> S::Preparation<'a, W>
where
    S: ScreenServicePort,
    W: SourceWordsServicePort,
{
    S::Preparation::from((owner, classifier))
}
