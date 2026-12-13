//! Replay and synthetic growth workloads for [`ryo_engine::ScreenService`].

use crate::corpus::{
    Branch, FixtureFile, check_all, check_ops, decode_capture, relation_shape, synthetic_file,
    write_file_tree,
};
use crate::fake_store::{Store, TestReader as FakeReader, TestTable};
use crate::programs::build_engine_programs;
use crate::screening::{
    BenchScreenEnv, bench_linked_language, bench_screen_language, build_binder,
    build_screen_service, screen_vocab,
};
use crate::walk::{ScanWalk, fill_functions, fill_token_links};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_engine::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    Screen as _, ScreenFile, ScreenRequirements, ScreenScratch, ScreenService, ScreenTarget,
    ScreenWord, Verdict, WordMatch, WordScan,
};
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::{FrontierPlace, RuleOrdinal};
use ryo_plan::{BindingNumber, BindingSlice, WorkerRule};
use ryo_programs::{Bind as _, BindLanguage, BindRequest, BoundPrograms, Programs};
use ryo_relations::{FileId, Relation};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::{Dictionary, Intern as _, Lookup as _, TextBytes, TextId, TextLookup};
use ryo_table::{
    CellWord, ColumnNumber, ColumnRead as _, Count, Position, RowNumber, Shape, StoreFactory as _,
    StoredRead as _, TableColumns as _, Tables as _, WorkerShare,
};
use ryo_tree::{ElementForm, FileTree, TreeRead as _, tree_write};
use std::hint::black_box;

/// Worker store type used by screen benchmarks.
type BenchStore = Store;
/// Worker table type used by screen benchmarks.
type BenchTable = TestTable;

/// Pre-built per-file `(path, source, tree, parse, words, functions, token_links)`.
struct PreparedFile(
    String,
    Vec<u8>,
    FileTree<Off>,
    ParseRecovery,
    Vec<TextId>,
    BenchTable,
    BenchTable,
);
/// Borrowed [`ScreenFile`] view `(file, store, dict, empty_table)`.
struct CorpusScreenFile<'a>(
    &'a PreparedFile,
    &'a BenchStore,
    &'a Dictionary<Off>,
    &'a BenchTable,
);

impl ScreenFile for CorpusScreenFile<'_> {
    type Tree = FileTree<Off>;
    type Reader<'r>
        = FakeReader<'r>
    where
        Self: 'r;
    fn tree(&self) -> &Self::Tree {
        &self.0.2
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
        test(self.2.text(word))
    }
    fn field_words(&self) -> &[CellWord] {
        &[]
    }
    fn find(&self, spelling: TextBytes<'_>) -> TextLookup {
        self.2.find(spelling)
    }
    fn projection_domain(&self, _: BindingNumber, _: FrontierPlace) -> DomainDemand {
        DomainDemand::Unneeded
    }
}

/// Builds one [`PreparedFile`] from a decoded [`FixtureFile`].
fn prepare_file(
    sources: &impl ryo_language::FileSources<ScanWalk<Off>>,
    idx: u32,
    file: &FixtureFile,
    store: &mut BenchStore,
    fn_shape: &Shape,
    link_shape: &Shape,
    dict: &mut Dictionary<Off>,
) -> Result<PreparedFile, ReplayError> {
    let mut tree = ryo_tree::FileTrees::empty(&ryo_tree::FileTreeFactory::new(Off));
    let mut writer = tree_write::service::writer(&mut tree, Count::from(512));
    write_file_tree(&mut writer, &file.events);
    let _done = tree_write::service::finished(&mut writer);
    let parse = if file.events.iter().any(|ev| ev.0 == 4) {
        ParseRecovery::Recovered
    } else {
        ParseRecovery::Whole
    };
    let (count, empty_id) = (
        usize::from(tree.element_count()),
        dict.intern(TextBytes::from(b"".as_slice())),
    );
    let mut words = Vec::with_capacity(count);
    for pos_idx in 0_usize..count {
        let pos = Position::from(u32::try_from(pos_idx).unwrap_or(u32::MAX));
        let span = tree.span_of(pos);
        let (st, en) = (
            usize::try_from(u32::from(span.start)).unwrap_or(usize::MAX),
            usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX),
        );
        let word = if tree.form_of(pos) == ElementForm::Token && st < en {
            file.source
                .get(st..en)
                .map_or(empty_id, |slice| dict.intern(TextBytes::from(slice)))
        } else {
            empty_id
        };
        words.push(word);
    }
    let funcs = fill_functions(
        sources,
        FileId::from(idx),
        Some(&tree),
        &file.source,
        store,
        fn_shape,
        dict,
    )?;
    let links = fill_token_links(
        sources,
        FileId::from(idx),
        &file.links,
        store,
        link_shape,
        dict,
    )?;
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
pub(crate) struct ScreenPrepared<I>(
    ScreenService<BenchScreenEnv<I>>,
    Programs,
    BoundPrograms,
    BenchStore,
    Dictionary<Off>,
    BenchTable,
    Vec<PreparedFile>,
)
where
    I: Instruments;

/// Shared setup helper creating `Programs`, `BoundPrograms`, store, dictionary, and files.
fn build_screen_state<I>(
    present: &str,
    raw: Vec<FixtureFile>,
    kit: I,
) -> Result<ScreenPrepared<I>, ReplayError>
where
    I: Instruments,
{
    let programs = build_engine_programs(present);
    let mut dict = ryo_symbols::Dictionaries::seeded(
        &ryo_symbols::DictionaryFactory::new(Off),
        ryo_programs::load::service::symbols(&programs),
    );
    let linked = bench_linked_language();
    let workers = [0_u32, 1].map(|ord| WorkerRule {
        rule: RuleOrdinal::from(ord),
        given: Vec::new(),
        binding: BindingNumber(Count::from(usize::try_from(ord).unwrap_or(0))),
        slice: BindingSlice::Ordinary,
    });
    let bound = build_binder(Off).bind(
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
    let count = u32::try_from(raw.len())
        .map_err(|_overflow| ReplayError::new("screen fixture contains too many files"))?;
    let walk = ScanWalk(
        std::sync::Arc::new((0..count).zip(raw).collect()),
        ryo_language::FillService::new(ryo_language::CatalogService, Off),
    );
    let sources = ryo_language::WalkFiles::new(&walk, &Off);
    let empty_table = fill_token_links(
        &sources,
        FileId::from(0),
        &[],
        &mut store,
        &link_shape,
        &mut dict,
    )?;
    let files = (0..count)
        .map(|idx| {
            let file = walk
                .0
                .get(&idx)
                .ok_or_else(|| ReplayError::new("missing screen fixture file"))?;
            prepare_file(
                &sources,
                idx,
                file,
                &mut store,
                &fn_shape,
                &link_shape,
                &mut dict,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ScreenPrepared(
        build_screen_service(kit),
        programs,
        bound,
        store,
        dict,
        empty_table,
        files,
    ))
}

/// Executes `prepare_screens` plus per-file `contents` and `checks`, optionally inside `bencher`.
fn run_screen_pass<I>(
    state: &mut ScreenPrepared<I>,
    bencher: Option<Bencher<'_, '_>>,
) -> ScreenObserved
where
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
            let view = CorpusScreenFile(file, &state.3, &state.4, &state.5);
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
impl<I> ReplayCase<I> for ScreenReplay
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("engine.screen.contents_and_checks");
    type Prepared = ScreenPrepared<I>;
    type Expected = ScreenObserved;
    type Output<'a>
        = ScreenObserved
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = decode_capture(capture)?;
        check_ops(
            capture,
            <Self as ReplayCase<I>>::OPERATION,
            fixture.files.len(),
        )?;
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
            prepared: build_screen_state(&fixture.present_word, fixture.files, kit)?,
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
    if let Ok(mut state) = build_screen_state("target", raw, Off) {
        let _ignored = run_screen_pass(&mut state, Some(bencher));
    }
}

/// Independent single-file decisions for a literal match, a miss, or recovered syntax.
pub(crate) fn branch_case(
    capture: &Capture,
    kit: ryo_replay::ComponentKit,
    branch: Branch,
) -> Result<Preparation<ScreenPrepared<ryo_replay::ComponentKit>, ScreenObserved>, ReplayError> {
    let (word, file) = crate::corpus::select_file(capture, branch)?;
    let (counts, verdicts) = match branch {
        Branch::Match => ([1, 0, 0, 2, 1], [Verdict::ExactCandidate; 2]),
        Branch::Miss => ([1, 0, 1, 1, 1], [Verdict::ExactCandidate, Verdict::Skip]),
        Branch::Recovered => ([1, 2, 0, 0, 1], [Verdict::Run; 2]),
    };
    Ok(Preparation {
        prepared: build_screen_state(&word, vec![file], kit)?,
        expected: ScreenObserved(counts, vec![verdicts], vec![Relation::Function]),
    })
}
