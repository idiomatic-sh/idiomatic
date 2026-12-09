//! Unit tests for `prepare_frozen_scan`, `open_worker_core`, and `resolve_file_demand`.

use super::schema::resolve_file_demand;
use super::service::{open_worker_core, prepare_frozen_scan};
use super::types::ScanScratch;
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::errors::FileRefusal;
use crate::scan::interface::WorkerState as _;
use crate::scan::types::{
    BindingLayout, EnabledRule, EnabledRules, FileLanguage, JobRules, RequestPlace, ScanBinding,
    ScanInputs, ScanLoad, ScanTarget, Selection, SelectionNumber, SyntaxGate,
};
use crate::screen::interface::Screen;
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use ryo_operators::{HostedNumber, OperatorFault, PreparedProgram, RuleOrdinal};
use ryo_plan::{BindingNumber, BindingSlice};
use ryo_programs::{Bind, BindEntry, BindRequest, BoundPrograms, Programs, RuleRefusal};
use ryo_relations::{CatalogService, TermsService};
use ryo_store::{ColumnPoolService, Stores};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern, TextBytes};
use ryo_table::{Count, Shape, TableFill, WorkerShare};
use ryo_tree::{LocateService, Presence};
use std::collections::BTreeMap;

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
        ryo_programs::bind::service::bound_programs(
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

#[test]
fn prepare_open_and_common_vs_individual_demand_memoization() {
    let mut seed_dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = seed_dict.reserve(TextBytes::from(&b""[..]));
    let programs = ryo_programs::load::service::programs(
        ryo_symbols::intern::service::freeze(seed_dict),
        absent,
        Vec::new(),
        Vec::new(),
    );
    let requirements = ScreenRequirements::default();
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

    let frozen = prepare_frozen_scan(inputs, &RefusingBind, &EmptyScreen, &CatalogService, &Off);
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let locate = LocateService::new(Off);
    let mut core = open_worker_core(
        &frozen,
        WorkerShare(Count::from(1_usize)),
        JobRules(&target_places),
        &stores,
        &locate,
        &TermsService,
        &Off,
    );

    let enabled = [EnabledRule {
        binding: BindingPlace(Count::from(0_usize)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let common_rules = EnabledRules {
        selection: Selection::Common(SelectionNumber::from(7_u32)),
        rules: &enabled,
    };
    let first = resolve_file_demand(&mut core, FileLanguage::Unclaimed, common_rules);
    assert_eq!(first.has_plan, Presence::Absent);
    assert_eq!(first.initial_refusals.len(), 1_usize);
    assert_eq!(core.common_demands.len(), 1_usize);

    let second = resolve_file_demand(&mut core, FileLanguage::Unclaimed, common_rules);
    assert_eq!(second.initial_refusals.len(), 1_usize);
    assert_eq!(core.common_demands.len(), 1_usize);

    let indiv_rules = EnabledRules {
        selection: Selection::Individual,
        rules: &enabled,
    };
    let third = resolve_file_demand(&mut core, FileLanguage::Unclaimed, indiv_rules);
    assert_eq!(third.initial_refusals.len(), 1_usize);
    assert_eq!(core.common_demands.len(), 1_usize);

    let counters = core.open_counters;
    let scratch: ScanScratch<'_, _, _, _, ()> =
        ScanScratch::from_parts(Some(core), counters, Vec::new());
    assert_eq!(
        scratch.open_counters().requirement_bindings,
        Count::from(0_usize)
    );
    scratch.close();
}
