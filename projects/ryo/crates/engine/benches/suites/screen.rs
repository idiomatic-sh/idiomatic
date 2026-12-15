//! Replay and synthetic growth workloads for [`ryo_engine::ScreenService`].

use crate::corpus::{
    Branch, FixtureFile, check_all, check_ops, decode_capture, relation_shape, synthetic_file,
    write_file_tree,
};
use crate::fake_store::{Store, TestReader as FakeReader, TestTable};
use crate::programs::build_engine_programs;
use crate::screening::{
    BenchScreenEnv, bench_linked_language, bench_screen_language, build_binder,
    build_exact_service, build_screen_service, screen_vocab,
};
use crate::walk::{fill_functions, fill_token_links};
use crate::workers::Workers;
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_engine::screen::concepts::clauses::types::ClauseBinding;
use ryo_engine::screen::concepts::compile::types::{
    DOMAIN_EMPTY, ExactProjectionSpec, NEED_EMPTY, RootIndex,
};
use ryo_engine::screen::concepts::exact::types::{
    ColumnProvenance, DomainColumnAlignment, FactKeyColumn, Proof,
};
use ryo_engine::{
    Completeness, DomainDemand, ExactAnalysis, Facts, LocationColumn, ParseRecovery, PositionWords,
    ProjectionCoverage, RowsKnown, Screen as _, ScreenFile, ScreenRequirements, ScreenScratch,
    ScreenService, ScreenTarget, ScreenWord, Verdict, WitnessProgram, WordMatch, WordScan,
};
use ryo_engine::{Occupancy, ProvedNodes as _, ScreenPlan as _, ScreenResults as _};
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::{
    BoundSource, FrontierPlace, InputNumber, OperatorName, PlanNodeId, PreparedProgram,
    RuleOrdinal, TreeForm,
};
use ryo_plan::lower::types::{BindingNumber, BindingSlice, WorkerRule};
use ryo_programs::{
    BindLanguage, BindRequest, BoundPrograms, Programs, bind::interface::BindServicePort as _,
};
use ryo_relations::{
    catalog::types::{
        Expansions, FactForm, FilledKey, Relation, RowScope, TreeCoverage, TreeReading,
    },
    cells::types::FileId,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::intern::interface::InternServicePort as Words;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::interface::TableServicePort;
use ryo_tree::trees::interface::TreesServicePort;

use ryo_symbols::lookup::types::TextBytes;
use ryo_symbols::lookup::types::TextId;
use ryo_symbols::lookup::types::TextLookup;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, Position, RowNumber},
    },
    table_columns::interface::TableColumnsServicePort as _,
    tables::{interface::TablesServicePort as _, types::WorkerShare},
    worker_tables::interface::WorkerTablesServicePort as _,
};
use ryo_tree::{
    tree_lookup::interface::TreeLookupServicePort as _,
    tree_read::{interface::TreeReadServicePort, types::ElementForm},
};
use std::hint::black_box;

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
/// Borrowed [`ScreenFile`] view `(file, store, dict, empty_table)`.
struct CorpusScreenFile<'a, O, R>(
    &'a PreparedFile<R>,
    &'a BenchStore,
    &'a Dictionary,
    &'a BenchTable,
    &'a O,
);

impl<R: TreeReadServicePort, O: Words<Instruments = Off>> ScreenFile
    for CorpusScreenFile<'_, O, R>
{
    type Reader<'r>
        = FakeReader<'r>
    where
        Self: 'r;
    fn tree(&self) -> &ryo_tree::tree_read::types::FileColumns {
        self.0.2.as_ref()
    }
    fn intersects(
        &self,
        kinds: &ryo_tree::tree_read::types::KindsPresent,
    ) -> ryo_tree::tree_read::types::Presence {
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
    fn read_in_part(&self) -> std::borrow::Cow<'_, [Relation]> {
        std::borrow::Cow::Borrowed(&[])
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
    fn any_word(
        &self,
        relation: Relation,
        column: ColumnNumber,
        mut test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        if relation != Relation::Function {
            return WordScan::NoneMatched;
        }
        let reader = self.1.read(&self.0.5);
        let cursor = reader.column(column);
        for row_idx in 0_usize..usize::from(reader.rows()) {
            let row = RowNumber::from(u32::try_from(row_idx).unwrap_or(u32::MAX));
            if let Ok(word_id) = u32::try_from(u64::from(cursor.at(row)))
                && test(ScreenWord::Known(TextId::from(word_id))) == WordMatch::Matches
            {
                return WordScan::Matched;
            }
        }
        WordScan::NoneMatched
    }
    fn test_text(
        &self,
        word: TextId,
        test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch {
        test(self.4.text(self.2, word))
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
    write_file_tree(writer, &file.events);
    let _done = writer.finished();
    let parse = if file.events.iter().any(|ev| ev.0 == 4) {
        ParseRecovery::Recovered
    } else {
        ParseRecovery::Whole
    };
    let (count, empty_id) = (
        usize::from(ryo_tree::tree_read::types::FileSummary::from(tree.as_ref()).elements),
        words_service.intern(dict, TextBytes::from(b"".as_slice())),
    );
    let mut words = Vec::with_capacity(count);
    for pos_idx in 0_usize..count {
        let pos = Position::from(u32::try_from(pos_idx).unwrap_or(u32::MAX));
        let span = ryo_tree::tree_read::types::Element::from((tree.as_ref(), pos)).span;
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
    let funcs = fill_functions(
        FileId::from(idx),
        Some(tree.as_ref()),
        &file.source,
        store,
        fn_shape,
        dict,
    )?;
    let links = fill_token_links(FileId::from(idx), &file.links, store, link_shape, dict)?;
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

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for ScreenObserved {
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
pub(crate) struct ScreenPrepared<I, D: Words<Instruments = I>, O: Words<Instruments = Off>, R>(
    ScreenService<BenchScreenEnv<I, D>>,
    Programs,
    BoundPrograms,
    BenchStore,
    Dictionary,
    BenchTable,
    Vec<PreparedFile<R>>,
    O,
)
where
    I: Instruments;

/// Check fixture expectations on a separate instance before creating the measured screen.
fn verify_exact_analysis(
    exact: &impl ExactAnalysis,
    programs: &Programs,
    bound: &BoundPrograms,
) -> Result<(), ReplayError> {
    let binding = BindingNumber(Count::from(0_usize));
    let plan = ryo_programs::bound_plan(bound);
    let node = ryo_programs::bound_emit(bound, binding).node;
    let function = Relation::Function;
    let form = exact.fact_form(function);
    if exact.scope_of(function) != RowScope::File
        || !matches!(
            form,
            FactForm::Filled {
                key: FilledKey::Unique(_),
                ..
            }
        )
        || exact.key_column_for(function, form) != FactKeyColumn::Indexed(ColumnNumber::from(0_u32))
        || exact.covers_own_tree(Relation::SyntaxTree, Expansions::Excluded)
            != TreeCoverage::OwnTree
        || exact.tree_reading(Relation::SyntaxTree) != TreeReading::Nodes
        || exact.operator_name(ryo_operators::prepare::service::call(plan, node))
            != OperatorName::Project
    {
        return Err(ReplayError::new(
            "screen fixture relation metadata mismatch",
        ));
    }
    let admitted = [ClauseBinding {
        rule: RuleOrdinal::from(0_u32),
        binding,
    }];
    let requirements = ScreenRequirements::for_programs(programs);
    let derived = exact.derive_binding_requirements(
        programs,
        &requirements,
        bound,
        &admitted,
        ScreenTarget::Unclaimed,
    );
    if derived.entries.len() != 1
        || derived.entries.first().map(|entry| entry.binding) != Some(binding)
        || usize::from(derived.insertions) != 1
    {
        return Err(ReplayError::new(
            "screen fixture must derive one fresh binding",
        ));
    }
    let source = BoundSource::Catalog {
        relation: function,
        slot: Count::from(0_usize),
    };
    let name = ColumnNumber::from(1_u32);
    let input = InputNumber::from(0_usize);
    let offers = rustc_hash::FxHashMap::default();
    if !matches!(exact.find_source_column(plan, &source, &ColumnName::from("name".to_owned())), Proof::Proven(info) if info.column == name && info.kind == CellKind::Symbol)
        || exact.input_column_kind(plan, &source, name) != Proof::Proven(CellKind::Symbol)
        || exact.trace_column_provenance(plan, node, input, name, &offers)
            != (ColumnProvenance::FactColumn {
                relation: function,
                column: name,
            })
        || exact.domain_column_alignment(
            plan,
            node,
            input,
            name,
            ColumnNumber::from(0_u32),
            &offers,
        ) != DomainColumnAlignment::Different
    {
        return Err(ReplayError::new("function.name must trace to the catalog"));
    }
    verify_projections(exact, plan, node)
}

/// Apply the fixture projection to a tree row with the same location ordinals as a function.
fn verify_projections(
    exact: &impl ExactAnalysis,
    plan: &PreparedProgram,
    node: PlanNodeId,
) -> Result<(), ReplayError> {
    let program = WitnessProgram::empty();
    let tree = BoundSource::Tree {
        relation: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: [0_u32, 1, 3, 4].map(ColumnNumber::from).into(),
    };
    let Proof::Proven(row) = exact.source_exact_row(&tree, DOMAIN_EMPTY, &program) else {
        return Err(ReplayError::new("tree input must have exact provenance"));
    };
    let projection = ExactProjectionSpec {
        node,
        kept_input: InputNumber::from(0_usize),
        parent_row: &row,
        out_domain: DOMAIN_EMPTY,
        guard: NEED_EMPTY,
        extra_facts: Box::new([]),
        require_node_id: ryo_tree::tree_read::types::Presence::Present,
    };
    let expected = [
        LocationColumn::Node,
        LocationColumn::File,
        LocationColumn::Span,
    ];
    for result in [
        exact.propagate_exact_row(plan, node, DOMAIN_EMPTY, &[&row]),
        exact.project_exact_from_input(plan, projection),
        exact.project_exact_same_node(
            plan,
            node,
            [&row, &row],
            DOMAIN_EMPTY,
            NEED_EMPTY,
            Box::new([]),
        ),
    ] {
        let Proof::Proven(projected) = result else {
            return Err(ReplayError::new("function projection lost node identity"));
        };
        let Proof::Proven(certificate) =
            exact.build_certificate(&program, RootIndex(0_usize), &projected)
        else {
            return Err(ReplayError::new(
                "location projection must produce a certificate",
            ));
        };
        if certificate.columns.as_ref() != expected
            || certificate.nodes != DOMAIN_EMPTY
            || !certificate.facts.is_empty()
        {
            return Err(ReplayError::new("screen fixture certificate mismatch"));
        }
    }
    Ok(())
}

/// Shared setup helper creating `Programs`, `BoundPrograms`, store, dictionary, and files.
fn build_screen_state<I, D, O, T, A, Prefix>(
    present: &str,
    raw: &[FixtureFile],
    kit: Workers<I, D, O, T, A, Prefix>,
) -> Result<ScreenPrepared<I, D, O, T::File>, ReplayError>
where
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    I: Instruments,
{
    let Workers {
        kit,
        dictionaries,
        unmeasured,
        trees,
        ..
    } = kit;
    let programs = build_engine_programs(present);
    let mut dict = unmeasured.seeded(ryo_programs::symbols(&programs));
    let linked = bench_linked_language();
    let workers = [0_u32, 1].map(|ord| WorkerRule {
        rule: RuleOrdinal::from(ord),
        given: Vec::new(),
        binding: BindingNumber(Count::from(usize::try_from(ord).unwrap_or(0))),
        slice: BindingSlice::Ordinary,
    });
    let bound = build_binder(unmeasured.clone(), unmeasured.clone()).bind(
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
    let fn_shape = store.prepare(&relation_shape(Relation::Function));
    let link_shape = store.prepare(&relation_shape(Relation::TokenLink));
    let empty_table = fill_token_links(FileId::from(0), &[], &mut store, &link_shape, &mut dict)?;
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
    verify_exact_analysis(&build_exact_service(Off), &programs, &bound)?;
    let exact = build_exact_service(kit.clone());
    Ok(ScreenPrepared(
        build_screen_service(dictionaries, kit, exact),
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
        &[synthetic_file(0, "target")],
        crate::workers::bind(Off),
    )?;
    let (kinds, fields) = screen_vocab();
    let lang = bench_screen_language(&kinds, &fields);
    let bindings = [BindingNumber(Count::from(0)), BindingNumber(Count::from(1))];
    let screens = state.0.prepare_screens(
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
    if screens.requirement_programs() != Count::from(2_usize)
        || screens.certified_roots() != Count::from(2_usize)
        || bindings.iter().any(|&binding| {
            screens.tree_needs(binding) != [ryo_programs::TreeNeed::Words]
                || !screens
                    .root_columns(binding)
                    .eq([Proof::Proven(columns.as_slice())])
        })
    {
        return Err(ReplayError::new(format!(
            "unexpected function plans {:?} {:?} {:?} {:?}",
            screens.requirement_programs(),
            screens.certified_roots(),
            bindings.map(|binding| screens.tree_needs(binding)),
            bindings.map(|binding| screens.root_columns(binding).collect::<Vec<_>>())
        )));
    }
    let file = state
        .6
        .first()
        .ok_or_else(|| ReplayError::new("missing three-token file"))?;
    let view = CorpusScreenFile(file, &state.3, &state.4, &state.5, &state.7);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run; 2];
    state
        .0
        .contents(&screens, &bindings, &view, &mut scratch, &mut verdicts);
    state
        .0
        .checks(&screens, &bindings, &view, &mut scratch, &mut verdicts);
    if verdicts != [Verdict::ExactCandidate; 2]
        || scratch.distinct_pairs() != Count::from(2_usize)
        || scratch.literal_positions() != Count::from(0_usize)
    {
        return Err(ReplayError::new(format!(
            "unexpected witness pass {:?} {:?} {:?}",
            verdicts,
            scratch.distinct_pairs(),
            scratch.literal_positions()
        )));
    }
    for (binding, positions) in bindings.into_iter().zip([&[2_u32, 3, 4][..], &[2_u32][..]]) {
        let mut locations = scratch.located(&screens, binding);
        let first = locations
            .next()
            .ok_or_else(|| ReplayError::new("missing certified location"))?;
        if locations.next().is_some()
            || first.columns != columns
            || first.nodes.occupancy() != Occupancy::Occupied
            || !first
                .nodes
                .iter()
                .eq(positions.iter().copied().map(Position::from))
        {
            return Err(ReplayError::new(format!(
                "incorrect locations for {binding:?}"
            )));
        }
    }
    Ok(())
}

/// Executes `prepare_screens` plus per-file `contents` and `checks`, optionally inside `bencher`.
fn run_screen_pass<I, D, O, R>(
    state: &mut ScreenPrepared<I, D, O, R>,
    bencher: Option<Bencher<'_, '_>>,
) -> ScreenObserved
where
    R: TreeReadServicePort,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    I: Instruments,
{
    let (kinds, fields) = screen_vocab();
    let (lang, reqs) = (
        bench_screen_language(&kinds, &fields),
        ScreenRequirements::for_programs(&state.1),
    );
    let (admitted, bindings) = (
        [RuleOrdinal::from(0), RuleOrdinal::from(1)],
        [BindingNumber(Count::from(0)), BindingNumber(Count::from(1))],
    );
    let screens = state.0.prepare_screens(
        &state.1,
        &reqs,
        &state.2,
        &admitted,
        ScreenTarget::Claimed(&lang),
        &mut state.4,
    );
    let mut scratch = ScreenScratch::default();
    let retain = bencher.is_none();
    let mut pass_once = || {
        let mut decisions = Vec::new();
        let mut obs = [
            0_u64,
            0,
            0,
            0,
            u64::try_from(screens.asked_first().len()).unwrap_or(u64::MAX),
        ];
        for file in &state.6 {
            let mut verdicts = [Verdict::Run; 2];
            let view = CorpusScreenFile(file, &state.3, &state.4, &state.5, &state.7);
            state
                .0
                .contents(&screens, &bindings, &view, &mut scratch, &mut verdicts);
            state
                .0
                .checks(&screens, &bindings, &view, &mut scratch, &mut verdicts);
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
                screens.asked_first().to_vec()
            } else {
                Vec::new()
            },
        )
    };
    if let Some(bench) = bencher {
        bench.bench_local(|| black_box(pass_once()));
        ScreenObserved::default()
    } else {
        pass_once()
    }
}

/// Replay `ScreenService` (`prepare_screens`, `contents`, `checks`) across the four corpora.
pub(crate) struct ScreenReplay;
impl<
    I,
    D: Words<Instruments = I>,
    O: Words<Instruments = Off>,
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
> ReplayCase<I, Workers<I, D, O, T, A, Prefix>> for ScreenReplay
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("engine.screen.contents_and_checks");
    type Prepared = ScreenPrepared<I, D, O, T::File>;
    type Expected = ScreenObserved;
    type Output<'a>
        = ScreenObserved
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: Workers<I, D, O, T, A, Prefix>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = decode_capture(capture)?;
        check_ops(
            capture,
            <Self as ReplayCase<I, Workers<I, D, O, T, A, Prefix>>>::OPERATION,
            fixture.files.len(),
        )?;
        verify_screen_views()?;
        let exp = fixture.expected;
        let mut decisions = Vec::with_capacity(fixture.files.len());
        for (ordinal, file) in fixture.files.iter().enumerate() {
            let rows =
                crate::corpus::expected_rows(file, ordinal, fixture.present_word.as_bytes())?;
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
        check_all(checks, &NAMES, &expected.0, &actual.0);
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

/// Divan growth workload timing `ScreenService` contents and witness checks across `count` files.
pub(crate) fn contents_and_checks(bencher: Bencher<'_, '_>, count: u32) {
    let raw: Vec<FixtureFile> = (0_u32..count)
        .map(|idx| synthetic_file(idx, "target"))
        .collect();
    if let Ok(mut state) = build_screen_state("target", &raw, crate::workers::bind(Off)) {
        let _ignored = run_screen_pass(&mut state, Some(bencher));
    }
}

/// Prepared screen component shared by the cold and recovered branches.
type BranchPreparation<D, O, R> = Result<
    Preparation<ScreenPrepared<ryo_replay::ComponentKit, D, O, R>, ScreenObserved>,
    ReplayError,
>;

/// Independent single-file decisions for a literal match, a miss, or recovered syntax.
pub(crate) fn branch_case<D, O, T, A, Prefix>(
    capture: &Capture,
    kit: Workers<ryo_replay::ComponentKit, D, O, T, A, Prefix>,
    branch: Branch,
) -> BranchPreparation<D, O, T::File>
where
    T: TreesServicePort,
    A: TableServicePort + 'static,
    Prefix: PrefixServicePort + 'static,
    D: Words<Instruments = ryo_replay::ComponentKit>,
    O: Words<Instruments = Off>,
{
    verify_screen_views()?;
    let (word, file) = crate::corpus::select_file(capture, branch)?;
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
