//! Unit tests for `FileVisitService`, `compute_file_demand`, `resolve_file_demand`, and `execute.close`.

use super::types::{GroupKey, ScanScratch};
use crate::scan::concepts::answers::types::{AnswerText, AnswerWord, RowKeeping};
use crate::scan::concepts::demand::interface::DemandServicePort as _;

use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::interface::FileVisitServicePort;
use crate::scan::concepts::outcomes::types::{BindingPlace, OpenCounters};
use crate::scan::errors::FileRefusal;
use crate::scan::interface::WorkerState as _;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, FileLanguage, JobRules, RequestPlace, ScanBinding,
    ScanInputs, ScanLoad, ScanTarget, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::ScreenServicePort as Screen;
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{HostedNumber, OperatorFault, PreparedProgram, RuleOrdinal};
use ryo_plan::lower::types::{BindingNumber, BindingSlice};
use ryo_programs::{
    BindEntry, BindRequest, BoundPrograms, Programs, RuleRefusal, bind::interface::BindServicePort,
};
use ryo_relations::{CatalogService, TermsService};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::{ColumnNumber, Shape},
        types::{CellKind, CellWord, ColumnName, Count, RowNumber, ShapeColumn},
    },
    tables::types::WorkerShare,
    worker_tables::interface::WorkerTablesServicePort as _,
};
use ryo_tree::tree_read::types::Presence;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

struct NoopHost;
impl HostTables for NoopHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }
    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<
        impl Iterator<Item = impl ExactSizeIterator<Item = crate::HostValue<'_>>>,
        FileRefusal,
    > {
        Ok(std::iter::empty::<std::iter::Empty<crate::HostValue<'_>>>())
    }
}

struct RefusingBind;
impl BindServicePort for RefusingBind {
    fn bind(
        &self,
        _programs: &Programs,
        request: BindRequest<'_>,
        _words: &mut ryo_symbols::intern::types::Dictionary,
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
            ryo_plan::lower::types::StepNodes::from(BTreeMap::new()),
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
        _words: &mut ryo_symbols::intern::types::Dictionary,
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

fn assert_interned_demand_borrows_without_cloning<S, L, H>(
    core: &super::types::ScanScratchCore<'_, S, L, H>,
    enabled: &[EnabledRule],
) where
    S: ryo_table::worker_tables::interface::WorkerTablesServicePort,
{
    let common_rules = EnabledRules {
        selection: SelectionNumber::from(7_u32),
        rules: enabled,
    };
    let mut common_demands = FxHashMap::default();
    let kit = instrumentation::recording::Recorder::default();
    let resolver = crate::scan::concepts::demand::factory::new(kit.clone());
    let first_ptr = core::ptr::from_ref(resolver.resolve_file_demand(
        &mut common_demands,
        core.shared,
        &core.host_refusals,
        FileLanguage::Unclaimed,
        common_rules,
    ));
    assert_eq!(common_demands.len(), 1_usize);
    let second = resolver.resolve_file_demand(
        &mut common_demands,
        core.shared,
        &core.host_refusals,
        FileLanguage::Unclaimed,
        common_rules,
    );
    assert_eq!(second.has_plan, Presence::Absent);
    assert_eq!(second.initial_refusals.len(), 1_usize);
    assert_eq!(core::ptr::from_ref(second), first_ptr);
    let third = resolver.resolve_file_demand(
        &mut common_demands,
        core.shared,
        &core.host_refusals,
        FileLanguage::Unclaimed,
        EnabledRules {
            selection: SelectionNumber::from(8_u32),
            rules: enabled,
        },
    );
    assert_eq!(third.initial_refusals.len(), 1_usize);
    assert_eq!(common_demands.len(), 2_usize);
    let snapshot = kit.snapshot().expect("balanced demand resolution");
    let point = &snapshot
        .threads
        .values()
        .next()
        .expect("this thread")
        .points["execute.scan.demand"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes.get("computed"), Some(&2));
    assert_eq!(point.outcomes.get("reused"), Some(&1));
}

#[test]
fn prepare_open_common_vs_individual_demand_and_close_point() {
    let seed_dict_service = ryo_symbols::factory::new(Off);
    let mut seed_dict = seed_dict_service.layer(&FrozenDictionary::default());
    let absent = seed_dict_service.reserve(&mut seed_dict, TextBytes::from(&b""[..]));
    let programs = ryo_programs::programs(
        seed_dict_service.freeze(seed_dict),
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
    let visit = super::factory::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores: Store::default(),
            bind: RefusingBind,
            prepare_screens: EmptyScreen,
        },
        crate::scan::service_test::fake_store::trees(Off).locate(),
        CatalogService,
        TermsService,
        ryo_symbols::factory::new(recorder.clone()),
        crate::scan::service_test::fake_store::table(recorder.clone()),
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
    let dict_a_service = ryo_symbols::factory::new(Off);
    let mut dict_a = dict_a_service.layer(&FrozenDictionary::default());
    let absent_a = dict_a_service.reserve(&mut dict_a, TextBytes::from(&b""[..]));
    let word_a = dict_a_service.intern(&mut dict_a, TextBytes::from(&b"alpha"[..]));
    let prog_a = ryo_programs::programs(
        dict_a_service.freeze(dict_a),
        absent_a,
        Vec::new(),
        Vec::new(),
    );

    let beta_words = ryo_symbols::factory::new(Off);
    let mut dict_b = beta_words.layer(&FrozenDictionary::default());
    let absent_b = beta_words.reserve(&mut dict_b, TextBytes::from(&b""[..]));
    let word_b = beta_words.intern(&mut dict_b, TextBytes::from(&b"beta"[..]));
    let prog_b =
        ryo_programs::programs(beta_words.freeze(dict_b), absent_b, Vec::new(), Vec::new());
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

    let visit = super::factory::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores: Store::default(),
            bind: RefusingBind,
            prepare_screens: EmptyScreen,
        },
        crate::scan::service_test::fake_store::trees(Off).locate(),
        CatalogService,
        TermsService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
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

    let bytes_a = dict_a_service.text(&group_a.dictionary, word_a);
    let bytes_b = beta_words.text(&group_b.dictionary, word_b);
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

struct CountingHost {
    shapes: Vec<Shape>,
    fills: AtomicUsize,
}

impl HostTables for CountingHost {
    fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<
        impl Iterator<Item = impl ExactSizeIterator<Item = crate::HostValue<'_>>>,
        FileRefusal,
    > {
        let _prev = self.fills.fetch_add(1_usize, Ordering::SeqCst);
        Ok(std::iter::once(std::iter::once(crate::HostValue::Text(
            TextBytes::from(&b"shared_host_token"[..]),
        ))))
    }
}

fn empty_test_programs() -> Programs {
    let dict_service = ryo_symbols::factory::new(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    ryo_programs::programs(dict_service.freeze(dict), absent, Vec::new(), Vec::new())
}

fn hosted_test_binding(load: usize, host_src: crate::scan::types::HostSource) -> ScanBinding {
    ScanBinding {
        load: Count::from(load),
        rule: RuleOrdinal::from(0_u32),
        slice: BindingSlice::Ordinary,
        hosted: Box::new([host_src]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    }
}

fn counting_host_visit_service()
-> impl FileVisitServicePort<Store, Locate = impl ryo_tree::locate::interface::LocateServicePort> {
    super::factory::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores: Store::default(),
            bind: RefusingBind,
            prepare_screens: EmptyScreen,
        },
        crate::scan::service_test::fake_store::trees(Off).locate(),
        CatalogService,
        TermsService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        Off,
    )
}

fn counting_symbol_host() -> CountingHost {
    CountingHost {
        shapes: vec![Shape::from(vec![ShapeColumn {
            name: ColumnName::from("sym".to_owned()),
            kind: CellKind::Symbol,
        }])],
        fills: AtomicUsize::new(0_usize),
    }
}

#[test]
fn share_with_hosts_materializes_host_tables_once_per_group_across_workers() {
    let (prog_a, prog_b) = (empty_test_programs(), empty_test_programs());
    let (req_a, req_b) = (
        ScreenRequirements::for_programs(&prog_a),
        ScreenRequirements::for_programs(&prog_b),
    );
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
    let host_src = crate::scan::types::HostSource {
        supplier: Count::from(0_usize),
        table: HostedNumber::from(0_u32),
    };
    let bindings = [
        hosted_test_binding(0_usize, host_src),
        hosted_test_binding(1_usize, host_src),
    ];
    let places = [
        BindingPlace(Count::from(0_usize)),
        BindingPlace(Count::from(1_usize)),
    ];
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &places,
    }];
    let hosts = [counting_symbol_host()];
    let visit = counting_host_visit_service();
    let shared = visit.share_with_hosts(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &[],
        hosted: &hosts,
    });
    assert_eq!(hosts[0].fills.load(Ordering::SeqCst), 2_usize);

    for _worker in 0_usize..4_usize {
        let mut core = visit.open_core_with_hosts(
            &shared,
            WorkerShare(Count::from(4_usize)),
            JobRules(&places),
        );
        assert!(core.groups.is_empty());
        visit.ensure_language_groups_opened(&mut core, FileLanguage::Unclaimed);
        for load_idx in 0_usize..2_usize {
            let key = GroupKey {
                load: Count::from(load_idx),
                language: FileLanguage::Unclaimed,
            };
            let table = core
                .group_host_tables
                .get(&key)
                .and_then(|map| map.get(&host_src))
                .expect("attached host table entry")
                .as_ref()
                .expect("host table ok");
            let reader = core.reader_store.read(table);
            assert_eq!(usize::from(reader.rows()), 1_usize);
            let cell = reader.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32));
            let text_id = ryo_symbols::lookup::types::TextId::from(
                u32::try_from(u64::from(cell)).expect("u32 text id"),
            );
            let wg = core.groups.get(&key).expect("worker group");
            assert_eq!(
                ryo_symbols::factory::new(Off).text(&wg.dictionary, text_id),
                TextBytes::from(&b"shared_host_token"[..]),
            );
        }
        let counters = core.open_counters;
        let scratch: ScanScratch<'_, _, _, _, (), Off> =
            ScanScratch::from_parts(Some(core), counters, Vec::new(), Off);
        scratch.close();
    }
    assert_eq!(hosts[0].fills.load(Ordering::SeqCst), 2_usize);
}

#[test]
fn share_with_hosts_mixed_language_groups_do_not_poison_host_refusals() {
    let prog = empty_test_programs();
    let req = ScreenRequirements::for_programs(&prog);
    let loads = [ScanLoad {
        programs: &prog,
        requirements: &req,
    }];
    let host_src = crate::scan::types::HostSource {
        supplier: Count::from(0_usize),
        table: HostedNumber::from(0_u32),
    };
    let mut unhosted = hosted_test_binding(0_usize, host_src);
    unhosted.hosted = Box::new([]);
    let bindings = [hosted_test_binding(0_usize, host_src), unhosted];
    let claimed_places = [BindingPlace(Count::from(0_usize))];
    let unclaimed_places = [BindingPlace(Count::from(1_usize))];
    let all_places = [
        BindingPlace(Count::from(0_usize)),
        BindingPlace(Count::from(1_usize)),
    ];
    let targets = [
        ScanTarget {
            language: FileLanguage::Claimed(ryo_language::LanguageNumber::from(0_u32)),
            bindings: &claimed_places,
        },
        ScanTarget {
            language: FileLanguage::Unclaimed,
            bindings: &unclaimed_places,
        },
    ];
    let hosts = [CountingHost {
        shapes: vec![Shape::from(vec![ShapeColumn {
            name: ColumnName::from("sym".to_owned()),
            kind: CellKind::Symbol,
        }])],
        fills: AtomicUsize::new(0_usize),
    }];
    let visit = super::factory::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores: Store::default(),
            bind: RefusingBind,
            prepare_screens: EmptyScreen,
        },
        crate::scan::service_test::fake_store::trees(Off).locate(),
        CatalogService,
        TermsService,
        ryo_symbols::factory::new(Off),
        crate::scan::service_test::fake_store::table(Off),
        Off,
    );
    let shared = visit.share_with_hosts(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &[],
        hosted: &hosts,
    });
    assert_eq!(hosts[0].fills.load(Ordering::SeqCst), 1_usize);

    let mut core = visit.open_core_with_hosts(
        &shared,
        WorkerShare(Count::from(2_usize)),
        JobRules(&all_places),
    );
    assert!(
        core.host_refusals.is_empty(),
        "group without host references must never poison host_refusals for sibling language groups"
    );
    let claimed_lang = FileLanguage::Claimed(ryo_language::LanguageNumber::from(0_u32));
    visit.ensure_language_groups_opened(&mut core, claimed_lang);
    visit.ensure_language_groups_opened(&mut core, FileLanguage::Unclaimed);
    let claimed_key = GroupKey {
        load: Count::from(0_usize),
        language: claimed_lang,
    };
    let claimed_table = core
        .group_host_tables
        .get(&claimed_key)
        .and_then(|map| map.get(&host_src))
        .expect("claimed group must have shared host entry")
        .as_ref()
        .expect("claimed group shared host entry must succeed");
    assert_eq!(
        usize::from(core.reader_store.read(claimed_table).rows()),
        1_usize,
        "claimed group must still receive its shared host table rows cleanly"
    );
    let unclaimed_key = GroupKey {
        load: Count::from(0_usize),
        language: FileLanguage::Unclaimed,
    };
    assert!(
        !core.group_host_tables.contains_key(&unclaimed_key),
        "unclaimed group with no hosted bindings must not attach empty or refused host tables"
    );
    let counters = core.open_counters;
    let scratch: ScanScratch<'_, _, _, _, (), Off> =
        ScanScratch::from_parts(Some(core), counters, Vec::new(), Off);
    scratch.close();
}

#[test]
fn share_with_hosts_deduplicates_across_sibling_languages_and_opens_worker_groups_lazily() {
    let prog = empty_test_programs();
    let req = ScreenRequirements::for_programs(&prog);
    let loads = [ScanLoad {
        programs: &prog,
        requirements: &req,
    }];
    let host_src = crate::scan::types::HostSource {
        supplier: Count::from(0_usize),
        table: HostedNumber::from(0_u32),
    };
    let bindings = [hosted_test_binding(0_usize, host_src)];
    let places = [BindingPlace(Count::from(0_usize))];
    let lang0 = FileLanguage::Claimed(ryo_language::LanguageNumber::from(0_u32));
    let lang1 = FileLanguage::Claimed(ryo_language::LanguageNumber::from(1_u32));
    let lang2 = FileLanguage::Claimed(ryo_language::LanguageNumber::from(2_u32));
    let targets = [
        ScanTarget {
            language: lang0,
            bindings: &places,
        },
        ScanTarget {
            language: lang1,
            bindings: &places,
        },
        ScanTarget {
            language: lang2,
            bindings: &places,
        },
        ScanTarget {
            language: FileLanguage::Unclaimed,
            bindings: &places,
        },
    ];
    let hosts = [counting_symbol_host()];
    let visit = counting_host_visit_service();
    let shared = visit.share_with_hosts(ScanInputs {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: &targets,
        paths: &[],
        hosted: &hosts,
    });
    assert_eq!(hosts[0].fills.load(Ordering::SeqCst), 1_usize);
    let k0 = GroupKey {
        load: Count::from(0_usize),
        language: lang0,
    };
    let k1 = GroupKey {
        load: Count::from(0_usize),
        language: lang1,
    };
    assert!(Arc::ptr_eq(
        shared.host_tables.groups.get(&k0).expect("k0 hosts"),
        shared.host_tables.groups.get(&k1).expect("k1 hosts"),
    ));

    let mut core = visit.open_core_with_hosts(
        &shared,
        WorkerShare(Count::from(1_usize)),
        JobRules(&places),
    );
    assert!(core.groups.is_empty());
    let mut demands = FxHashMap::default();
    let _demand = crate::scan::concepts::demand::factory::new(Off).resolve_file_demand(
        &mut demands,
        core.shared,
        &core.host_refusals,
        lang1,
        EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: &[],
        },
    );
    visit.ensure_language_groups_opened(&mut core, lang1);
    let counters = core.open_counters;
    let mut scratch: ScanScratch<'_, _, _, _, (), Off> =
        ScanScratch::from_parts(Some(core), counters, Vec::new(), Off);
    let core_ref = scratch.core_mut().expect("core present");
    assert_eq!(core_ref.groups.len(), 1_usize);
    assert!(core_ref.groups.contains_key(&k1));
    assert!(!core_ref.groups.contains_key(&k0));
    scratch.close();
}

#[test]
fn worker_preparation_defers_until_the_requested_language() {
    let recorder = instrumentation::recording::Recorder::default();
    let service = super::factory::new(
        crate::scan::concepts::file_visit::types::FilePreparation {
            stores: Store::default(),
            bind: RefusingBind,
            prepare_screens: EmptyScreen,
        },
        crate::scan::service_test::fake_store::trees(Off).locate(),
        CatalogService,
        TermsService,
        ryo_symbols::factory::new(recorder.clone()),
        crate::scan::service_test::fake_store::table(recorder.clone()),
        recorder.clone(),
    );

    check(&service);
    let snapshot = recorder.snapshot().expect("balanced preparation and open");
    let points = &snapshot
        .threads
        .values()
        .next()
        .expect("this thread")
        .points;
    assert_eq!(points["execute.share"].calls, 5);
    assert_eq!(points["execute.open.seeded"].calls, 3);
}

fn check(service: &impl FileVisitServicePort<Store>) {
    let programs = empty_test_programs();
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
    let places = [BindingPlace(Count::from(0_usize))];
    let targets = [ScanTarget {
        language: FileLanguage::Unclaimed,
        bindings: &places,
    }];
    let inputs = |active| ScanInputs::<NoopHost> {
        loads: &loads,
        bindings: &bindings,
        languages: &[],
        targets: active,
        paths: &[],
        hosted: &[],
    };
    let expected = FxHashSet::from_iter([FileLanguage::Unclaimed]);
    assert_eq!(service.share(inputs(&targets)).target_languages, expected);
    assert_eq!(
        service
            .share_with_hosts(inputs(&targets))
            .frozen
            .target_languages,
        expected
    );
    assert_eq!(
        service
            .share_with_hosts(inputs(&[]))
            .frozen
            .target_languages,
        FxHashSet::default()
    );
    let share = WorkerShare(Count::from(1_usize));
    let frozen = service.share(inputs(&targets));
    assert_eq!(
        service
            .open_core(&frozen, share, JobRules(&places))
            .open_counters,
        OpenCounters::default()
    );
    let shared = service.share_with_hosts(inputs(&targets));
    assert_eq!(
        service
            .open_core_with_hosts(&shared, share, JobRules(&places))
            .open_counters,
        OpenCounters::default()
    );
    let mut core = service.open_core_with_hosts(&shared, share, JobRules(&places));
    assert_eq!(core.groups.len(), 0);
    service.ensure_language_groups_opened(
        &mut core,
        FileLanguage::Claimed(ryo_language::LanguageNumber::from(0_u32)),
    );
    assert_eq!(core.groups.len(), 0);
    service.ensure_language_groups_opened(&mut core, FileLanguage::Unclaimed);
    assert_eq!(core.groups.len(), 1);
    service.ensure_language_groups_opened(&mut core, FileLanguage::Unclaimed);
    assert_eq!(core.groups.len(), 1);
}
