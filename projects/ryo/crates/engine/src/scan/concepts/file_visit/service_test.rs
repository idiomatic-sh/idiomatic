//! Unit tests for `FileVisitService`, `compute_file_demand`, `resolve_file_demand`, and `execute.close`.

use super::service::{FileVisitService, compute_file_demand, resolve_file_demand};
use super::types::{FrozenScan, GroupKey, ScanScratch};
use crate::scan::concepts::answers::types::{AnswerText, AnswerWord, RowKeeping};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::outcomes::types::{BindingPlace, OpenCounters};
use crate::scan::errors::FileRefusal;
use crate::scan::interface::WorkerState as _;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, FileLanguage, JobRules, RequestPlace, ScanBinding,
    ScanInputs, ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::Screen;
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{HostedNumber, OperatorFault, PreparedProgram, RuleOrdinal};
use ryo_plan::{BindingNumber, BindingSlice};
use ryo_programs::{Bind, BindEntry, BindRequest, BoundPrograms, Programs, RuleRefusal};
use ryo_relations::{CatalogService, TermsService};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, Lookup as _, TextBytes};
use ryo_table::{CellWord, Count, Shape, TableFill, WorkerShare};
use ryo_tree::{LocateService, Presence};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

struct NoopHost;
impl HostTables for NoopHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn fill<W>(
        &self,
        _relation: HostedNumber,
        _words: &mut Dictionary,
        _fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
    }
}

struct RefusingBind;
impl Bind for RefusingBind {
    fn bind(
        &self,
        _programs: &Programs,
        request: BindRequest<'_>,
        _words: &mut impl Intern,
    ) -> BoundPrograms {
        let entries = request
            .bindings
            .iter()
            .map(|rule| BindEntry {
                rule: rule.rule,
                binding: rule.binding,
                result: Err(RuleRefusal::Operator(OperatorFault::MissingInput)),
            })
            .collect();
        ryo_programs::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            entries,
        )
    }
}

struct EmptyScreen;
impl Screen for EmptyScreen {
    fn prepare_screens(
        &self,
        _programs: &Programs,
        _requirements: &ScreenRequirements,
        _bound: &BoundPrograms,
        _admitted: &[RuleOrdinal],
        _target: ScreenTarget<'_>,
        _words: &mut impl Intern,
    ) -> Screens {
        Screens::empty()
    }
    fn contents<F>(
        &self,
        _screens: &Screens,
        _bindings: &[BindingNumber],
        _file: &F,
        _scratch: &mut ScreenScratch,
        _verdicts: &mut [Verdict],
    ) where
        F: crate::screen::interface::ScreenFile,
    {
    }
    fn checks<F>(
        &self,
        _screens: &Screens,
        _bindings: &[BindingNumber],
        _file: &F,
        _scratch: &mut ScreenScratch,
        _verdicts: &mut [Verdict],
    ) where
        F: crate::screen::interface::ScreenFile,
    {
    }
}

#[derive(Clone, Default)]
struct RecordingInstruments {
    entered: Arc<Mutex<Vec<String>>>,
    left: Arc<Mutex<Vec<String>>>,
}

impl Instruments for RecordingInstruments {
    type Start = String;

    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&'static str>::from(point).to_owned();
        if let Ok(mut guard) = self.entered.lock() {
            guard.push(name.clone());
        }
        name
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        if let Ok(mut guard) = self.left.lock() {
            guard.push(start);
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

#[test]
fn compute_file_demand_records_out_of_range_binding_as_unbound() {
    let frozen = FrozenScan::<()> {
        bindings: &[],
        languages: &[],
        paths: &[],
        hosted: &[],
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups: BTreeMap::new(),
        target_languages: FxHashSet::default(),
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    };
    let enabled = [EnabledRule {
        binding: BindingPlace(Count::from(4_usize)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let demand = compute_file_demand::<()>(
        &frozen,
        &BTreeMap::new(),
        FileLanguage::Unclaimed,
        EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: &enabled,
        },
    );
    assert_eq!(demand.has_plan, Presence::Absent);
    assert_eq!(demand.initial_refusals.len(), 1_usize);
    assert!(matches!(
        demand.initial_refusals[0].refusal,
        FileRefusal::Unbound(_)
    ));
}

fn assert_interned_demand_borrows_without_cloning<S, L, H>(
    core: &super::types::ScanScratchCore<'_, S, L, H>,
    enabled: &[EnabledRule],
) where
    S: ryo_table::Tables,
{
    let common_rules = EnabledRules {
        selection: SelectionNumber::from(7_u32),
        rules: enabled,
    };
    let mut common_demands = FxHashMap::default();
    let first_ptr = core::ptr::from_ref(resolve_file_demand(
        &mut common_demands,
        core,
        FileLanguage::Unclaimed,
        common_rules,
    ));
    assert_eq!(common_demands.len(), 1_usize);
    let second = resolve_file_demand(
        &mut common_demands,
        core,
        FileLanguage::Unclaimed,
        common_rules,
    );
    assert_eq!(second.has_plan, Presence::Absent);
    assert_eq!(second.initial_refusals.len(), 1_usize);
    assert_eq!(core::ptr::from_ref(second), first_ptr);
    let third = resolve_file_demand(
        &mut common_demands,
        core,
        FileLanguage::Unclaimed,
        EnabledRules {
            selection: SelectionNumber::from(8_u32),
            rules: enabled,
        },
    );
    assert_eq!(third.initial_refusals.len(), 1_usize);
    assert_eq!(common_demands.len(), 2_usize);
}

#[test]
fn prepare_open_common_vs_individual_demand_and_close_point() {
    let mut seed_dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = seed_dict.reserve(TextBytes::from(&b""[..]));
    let programs = ryo_programs::programs(
        ryo_symbols::intern::service::freeze(seed_dict),
        absent,
        Vec::new(),
        Vec::new(),
    );
    let requirements = ScreenRequirements::for_programs(&programs);
    let loads = [ScanLoad {
        programs: &programs,
        requirements: &requirements,
    }];
    let bindings = [ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(0_u32),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    }];
    let target_places = [BindingPlace(Count::from(0_usize))];
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &target_places,
    }];
    let hosts: [NoopHost; 0] = [];
    let inputs = ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &[],
        hosted: &hosts,
    };

    let recorder = RecordingInstruments::default();
    let visit = FileVisitService::new(
        Store::default(),
        RefusingBind,
        EmptyScreen,
        LocateService::new(Off),
        CatalogService,
        TermsService,
        recorder.clone(),
    );
    let frozen = visit.share(inputs);
    let core = visit.open_core(
        &frozen,
        WorkerShare(Count::from(1_usize)),
        JobRules(&target_places),
    );

    let enabled = [EnabledRule {
        binding: BindingPlace(Count::from(0_usize)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    assert_interned_demand_borrows_without_cloning(&core, &enabled);

    let counters = core.open_counters;
    let scratch: ScanScratch<'_, _, _, _, (), RecordingInstruments> =
        ScanScratch::from_parts(Some(core), counters, Vec::new(), recorder.clone());
    assert_eq!(
        scratch.open_counters().requirement_bindings,
        Count::from(0_usize)
    );
    scratch.close();

    let entered = recorder.entered.lock().expect("entered lock");
    let left = recorder.left.lock().expect("left lock");
    assert_eq!(
        entered
            .iter()
            .filter(|point| point.as_str() == "execute.close")
            .count(),
        1_usize
    );
    assert_eq!(
        left.iter()
            .filter(|point| point.as_str() == "execute.close")
            .count(),
        1_usize
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "Regression test constructs two separately seeded loads in one worker to prove AnswerWords isolation at identical TextIds."
)]
#[test]
fn two_groups_in_one_worker_have_isolated_answer_words_at_same_text_id() {
    let mut dict_a = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent_a = dict_a.reserve(TextBytes::from(&b""[..]));
    let word_a = dict_a.intern(TextBytes::from(&b"alpha"[..]));
    let prog_a = ryo_programs::programs(
        ryo_symbols::intern::service::freeze(dict_a),
        absent_a,
        Vec::new(),
        Vec::new(),
    );

    let mut dict_b = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent_b = dict_b.reserve(TextBytes::from(&b""[..]));
    let word_b = dict_b.intern(TextBytes::from(&b"beta"[..]));
    let prog_b = ryo_programs::programs(
        ryo_symbols::intern::service::freeze(dict_b),
        absent_b,
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(word_a, word_b, "both loads must share the same TextId");

    let req_a = ScreenRequirements::for_programs(&prog_a);
    let req_b = ScreenRequirements::for_programs(&prog_b);
    let loads = [
        ScanLoad {
            programs: &prog_a,
            requirements: &req_a,
        },
        ScanLoad {
            programs: &prog_b,
            requirements: &req_b,
        },
    ];
    let bindings = [
        ScanBinding {
            load: Count::from(0_usize),
            rule: RuleOrdinal::from(0_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
        ScanBinding {
            load: Count::from(1_usize),
            rule: RuleOrdinal::from(0_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
    ];
    let places = [
        BindingPlace(Count::from(0_usize)),
        BindingPlace(Count::from(1_usize)),
    ];
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &places,
    }];
    let hosts: [NoopHost; 0] = [];
    let inputs = ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &[],
        hosted: &hosts,
    };

    let visit = FileVisitService::new(
        Store::default(),
        RefusingBind,
        EmptyScreen,
        LocateService::new(Off),
        CatalogService,
        TermsService,
        Off,
    );
    let frozen = visit.share(inputs);
    let core = visit.open_core(
        &frozen,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );

    let key_a = GroupKey {
        load: Count::from(0_usize),
        language: FileLanguage::Unclaimed,
    };
    let key_b = GroupKey {
        load: Count::from(1_usize),
        language: FileLanguage::Unclaimed,
    };
    let group_a = core.groups.get(&key_a).expect("group A");
    let group_b = core.groups.get(&key_b).expect("group B");

    let bytes_a = group_a.dictionary.text(word_a);
    let bytes_b = group_b.dictionary.text(word_b);
    let id_a = group_a
        .answer_words
        .with_write(|inner| inner.intern_symbol_bytes(bytes_a))
        .expect("utf8 a");
    let id_b = group_b
        .answer_words
        .with_write(|inner| inner.intern_symbol_bytes(bytes_b))
        .expect("utf8 b");

    assert_eq!(
        group_a
            .answer_words
            .read()
            .text(CellWord::from(u64::from(u32::from(id_a)))),
        AnswerWord::Known(AnswerText::from("alpha".to_owned()))
    );
    assert_eq!(
        group_b
            .answer_words
            .read()
            .text(CellWord::from(u64::from(u32::from(id_b)))),
        AnswerWord::Known(AnswerText::from("beta".to_owned()))
    );

    let counters = core.open_counters;
    let scratch: ScanScratch<'_, _, _, _, (), Off> =
        ScanScratch::from_parts(Some(core), counters, Vec::new(), Off);
    scratch.close();
}
