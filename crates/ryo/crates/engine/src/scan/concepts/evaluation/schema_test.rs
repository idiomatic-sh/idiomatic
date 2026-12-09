//! Unit tests for `evaluation::schema` helpers.

use super::schema::flush_carried_frontiers;
use crate::scan::concepts::crossing_origins::service::CarryBatch;
use crate::scan::concepts::crossing_origins::types::{CutFrontier, SinkEvent};
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::file_visit::service::{open_worker_core, prepare_frozen_scan};
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::concepts::rule_dispatch::types::{QueuedFrontier, QueuedFrontierKind};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileLanguage, JobRules, RequestPlace, ScanInputs};
use crate::screen::interface::Screen;
use crate::screen::types::{ScreenRequirements, ScreenScratch, ScreenTarget, Screens, Verdict};
use instrumentation::Off;
use ryo_operators::{HostedNumber, PreparedProgram, RuleOrdinal};
use ryo_plan::BindingNumber;
use ryo_programs::{Bind, BindRequest, BoundPrograms, Programs};
use ryo_relations::{CatalogService, FileId, TermsService};
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::{Dictionary, Intern};
use ryo_table::{Count, Shape, TableFill, WorkerShare};
use ryo_tree::LocateService;
use std::collections::BTreeMap;

type TestStore = Store<ColumnPoolService<Off>, Off>;

struct EmptyHost;
impl HostTables for EmptyHost {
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

struct EmptyBind;
impl Bind for EmptyBind {
    fn bind(
        &self,
        _programs: &Programs,
        _request: BindRequest<'_>,
        _words: &mut impl Intern,
    ) -> BoundPrograms {
        ryo_programs::bind::service::bound_programs(
            PreparedProgram::default(),
            ryo_plan::lower::service::step_nodes(BTreeMap::new()),
            Vec::new(),
            Vec::new(),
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
fn flush_carried_frontiers_emits_queued_frontiers() {
    let hosts: [EmptyHost; 0] = [];
    let inputs = ScanInputs {
        loads: &[],
        bindings: &[],
        languages: &[],
        targets: &[],
        paths: &[],
        hosted: &hosts,
    };
    let frozen = prepare_frozen_scan(inputs, &EmptyBind, &EmptyScreen, &CatalogService, &Off);
    let stores = Stores::new(ColumnPoolService::new(Off), Off);
    let locate = LocateService::new(Off);
    let mut core = open_worker_core(
        &frozen,
        WorkerShare(Count::from(1_usize)),
        JobRules(&[]),
        &stores,
        &locate,
        &TermsService,
        &Off,
    );
    let batches: BTreeMap<_, CarryBatch<TestStore>> = BTreeMap::new();
    let queued = vec![QueuedFrontier {
        binding: BindingPlace(Count::from(0_usize)),
        request: RequestPlace::from(1_u32),
        kind: QueuedFrontierKind::SyntaxRejected,
    }];
    let mut seen_syntax_rejected = 0_usize;
    let mut sink = |event: SinkEvent<'_, '_, TestStore>| {
        if let SinkEvent::Frontier {
            part: CutFrontier::SyntaxRejected,
            ..
        } = event
        {
            seen_syntax_rejected += 1_usize;
        }
        Ok(())
    };
    flush_carried_frontiers(
        FileId::from(0_u32),
        FileLanguage::Unclaimed,
        &batches,
        &queued,
        &mut core,
        &mut sink,
    );
    assert_eq!(seen_syntax_rejected, 1_usize);
}
