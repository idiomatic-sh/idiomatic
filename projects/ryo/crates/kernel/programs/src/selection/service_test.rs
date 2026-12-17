//! Exercise every selected component through its production service contract.
use super::interface::SelectionServicePort;
use crate::bind::interface::BindServicePort;
use crate::bind::types::BindLanguage;
use crate::bind::types::BindRequest;
use crate::cases;
use crate::cases::ExpectedLoad;
use crate::cases::MissingBinding;
use crate::cases::MockLower;
use crate::cases::MockPrepare;
use crate::cases::base;
use crate::cases::catalog_rel;
use crate::composition::BindParts;
use crate::composition::LoadParts;
use crate::composition::SnapshotParts;
use crate::load::interface::LoadServicePort;
use crate::load::types::LoadRequest;
use crate::load::types::PackSource;
use crate::load::types::ProgramCutView;
use crate::load::types::ProgramEmitView;
use crate::load::types::ProgramParts;
use crate::load::types::Programs;
use crate::load::types::RuleSource;
use crate::program_snapshot::interface::ProgramSnapshotServicePort;
use crate::program_snapshot::types::ProgramsSnapshotFault;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::types::BindingNumber;

use ryo_ryoql::parse::types::RuleText;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextId;

#[test]
fn selected_components_handle_real_requests() {
    let dictionaries = crate::composition::symbols(Off);
    let ordinal = 19_u32.into();
    let planned = cases::local_rule(ordinal, vec![base(0)], 0);
    let plan = cases::make_plan(
        vec![catalog_rel(
            ryo_relations::catalog::types::Relation::Function,
        )],
        vec![planned],
        Vec::new(),
    );
    let load_parts = |configured| LoadParts {
        parse: ryo_ryoql::factory::new(crate::graph::reader(Off), Off),
        lower: MockLower::with_plan(crate::lower_fixture::real_lower(), configured),
        prepare: crate::lower_fixture::scripted_prepare(
            MockPrepare::default(),
            dictionaries.clone(),
        ),
        terms: crate::graph::terms(Off),
        catalog: crate::graph::relations(Off),
        dictionaries: dictionaries.clone(),
        instruments: Off,
    };
    let selected = crate::composition::load(load_parts(plan)).loader();
    let accepted = cases::load_pack(&selected, &["selected"], &[ordinal], &[]);
    assert!(accepted.refused.is_empty(), "{:?}", accepted.refused);
    let index = &accepted.programs.as_ref().admitted_index;
    assert_eq!(index.len(), 1);
    assert_eq!(index.get(&ordinal), Some(&0_usize.into()));
    assert!(matches!(
        ProgramCutView::from((&accepted.programs, ordinal))
            .0
            .expect("recorded program metadata"),
        ryo_plan::partition::types::RuleCut::FileLocal
    ));
    assert_eq!(
        u32::from(
            ProgramEmitView::from((&accepted.programs, ordinal))
                .0
                .expect("recorded program metadata")
                .subject_column
        ),
        0
    );

    let loader = load_parts(cases::make_plan(Vec::new(), Vec::new(), Vec::new()));
    let binder = BindParts {
        lower: MockLower::empty(crate::lower_fixture::real_lower()),
        prepare: crate::lower_fixture::scripted_prepare(
            MockPrepare::default(),
            dictionaries.clone(),
        ),
        catalog: crate::graph::relations(Off),
        dictionaries: dictionaries.clone(),
        instruments: Off,
    };
    let snapshots = SnapshotParts {
        plan_codec: crate::composition::codec(Off),
        dictionaries,
        instruments: Off,
    };
    // Both selectors use the same configuration. Each consumes its input once.
    let second = SnapshotParts {
        plan_codec: snapshots.plan_codec.clone(),
        dictionaries: snapshots.dictionaries.clone(),
        instruments: Off,
    };
    check(
        crate::composition::load(loader),
        crate::composition::bind(binder),
        crate::composition::snapshot(snapshots),
        crate::composition::snapshot(second),
    );
}
fn check(
    loading: impl SelectionServicePort<Output: LoadServicePort>,
    binding_owner: impl SelectionServicePort<Output: BindServicePort>,
    codec: impl SelectionServicePort<Output: ProgramSnapshotServicePort>,
    second: impl SelectionServicePort<Output: ProgramSnapshotServicePort>,
) {
    let ordinal = 19_u32.into();
    let modules = cases::empty_catalog();
    let id = cases::rule_id("selected");
    let text = RuleText::Written(cases::SAMPLE_QUERY.to_owned().into());
    let rules = [RuleSource {
        rule: &id,
        role: RuleRole::Emits,
        text: &text,
        parameters: &[],
        observes: &[],
        ordinal,
        tables: &[],
    }];
    let packs = [PackSource {
        modules: &modules,
        rules: &rules,
    }];
    let request = LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: &[],
    };
    let missing = ExpectedLoad::MissingEmit(ordinal);
    assert_eq!(loading.loader().load(request), missing);
    let empty = Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: 0_u32.into(),
        catalogs: Vec::new(),
        rules: Vec::new(),
    });
    let binding = BindingNumber(5.into());
    let workers = [cases::ordinary_worker(73_u32.into(), binding)];
    let mut words = crate::composition::symbols(Off).layer(&FrozenDictionary::default());
    let bind_request = BindRequest {
        language: BindLanguage::Unclaimed,
        bindings: &workers,
        kind_words: &[],
    };
    let expected = MissingBinding(binding);
    assert_eq!(
        binding_owner
            .binder()
            .bind(&empty, bind_request, &mut words),
        expected
    );
    let refused = crate::lower_fixture::load_plan(
        cases::make_plan(Vec::new(), Vec::new(), Vec::new()),
        &[ordinal],
        &[],
    );
    assert_eq!(refused, missing);
    let absent = TextId::from(0_u32);
    assert_eq!(
        codec
            .snapshots()
            .snapshot_programs(&empty)
            .map(|snapshot| snapshot.absent),
        Ok(absent)
    );
    assert_eq!(
        second
            .snapshots()
            .snapshot_programs(&refused.programs)
            .map(|snapshot| snapshot.absent),
        Err(ProgramsSnapshotFault::HasRefusals)
    );
}
#[test]
fn each_record_lends_the_original_recorder() {
    let load = LoadParts {
        parse: (),
        lower: (),
        prepare: (),
        terms: (),
        catalog: (),
        dictionaries: (),
        instruments: Recorder::default(),
    };
    assert!(std::ptr::eq(load.as_ref(), &raw const load.instruments));
    let bind = BindParts {
        lower: (),
        prepare: (),
        catalog: (),
        dictionaries: (),
        instruments: Recorder::default(),
    };
    assert!(std::ptr::eq(bind.as_ref(), &raw const bind.instruments));
    let snapshot = SnapshotParts {
        plan_codec: (),
        dictionaries: (),
        instruments: Recorder::default(),
    };
    assert!(std::ptr::eq(
        snapshot.as_ref(),
        &raw const snapshot.instruments
    ));
}
