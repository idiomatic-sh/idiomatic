//! Unit tests for rule partitioning (`FileLocal`, `ProjectOnly`, `Split`), crossings, and cuts.

use crate::cases;
use crate::cases::LogEvent;
use crate::cases::TestEventLog;
use crate::cases_test::graph as setup;
use crate::cases_test::lower_fixture;
use crate::expansion::interface::ExpandRequest;
use crate::expansion::interface::ExpansionServicePort as _;
use crate::expansion::types::BaseUses;
use crate::expansion::types::Emitted;
use crate::expansion::types::Readers;
use crate::expansion::types::RuleEmit;
use crate::expansion::types::Steps;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::types::LowerRequest;
use crate::partition::interface::PartitionServicePort;
use crate::partition::service as partition;
use crate::partition::types::BaseUse;
use crate::partition::types::CrossingBound;
use crate::partition::types::PartitionedRule;
use crate::partition::types::PartitionedRuleData;
use crate::partition::types::RuleCut;
use crate::partition::types::RuleSlice;
use instrumentation::Off;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::description::types::HostColumnName;
use ryo_relations::description::types::HostKind;
use ryo_relations::description::types::HostRelationName;
use ryo_relations::description::types::HostedColumn;
use ryo_relations::description::types::HostedRelation;
use ryo_symbols::lookup::types::TextBytes;
use ryo_tree::tree_read::types::Presence;

/// Test-local [`PartitionServicePort`] answering `FileLocal` for every rule to prove seam swapping.
struct AlwaysFileLocal;

impl PartitionServicePort for AlwaysFileLocal {
    fn cut(&self, steps: &Steps, _rule: RuleOrdinal) -> PartitionedRule {
        let count = steps[..].len();
        PartitionedRule::from(PartitionedRuleData {
            cut: RuleCut::FileLocal,
            slice: RuleSlice::Unsliced,
            scopes: vec![StepScope::PerFile; count],
        })
    }
}

/// Shared purely file-scoped syntax-tree query used across cut tests.
const FILE_LOCAL_SYNTAX_QUERY: &str = "\
let n = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
emit n subject \"file\" key(\"span\");";

fn project_hosted(name: &str) -> HostedRelation {
    HostedRelation {
        name: HostRelationName::from(String::from(name)),
        columns: vec![
            HostedColumn {
                name: HostColumnName::from(String::from("tag")),
                kind: HostKind::Text,
            },
            HostedColumn {
                name: HostColumnName::from(String::from("group")),
                kind: HostKind::Text,
            },
        ],
    }
}

#[test]
fn rule_cut_three_cases() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let hosted = vec![project_hosted("ext-tags")];

    // 1. FileLocal: purely file-scoped syntax-tree query.
    let local_plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack(
            "cut-local",
            FILE_LOCAL_SYNTAX_QUERY,
        )],
        hosted: &hosted,
        declared: &[],
        kinds: &kinds,
    });
    assert!(
        local_plan.unplanned.is_empty(),
        "{:?}",
        local_plan.unplanned
    );
    assert!(matches!(local_plan.rules[0].cut, RuleCut::FileLocal));

    // 2. ProjectOnly: reads only a project-held hosted relation (no file-local bases).
    let project_only_q = "\
let p = select tag, group from \"ext-tags\" where tag = \"important\";
emit p subject \"tag\" key(\"group\");";
    let project_plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("cut-project", project_only_q)],
        hosted: &hosted,
        declared: &[],
        kinds: &kinds,
    });
    assert!(
        project_plan.unplanned.is_empty(),
        "{:?}",
        project_plan.unplanned
    );
    assert!(matches!(project_plan.rules[0].cut, RuleCut::ProjectOnly));

    // 3. Split: joins a file-local syntax-tree step with a project-scoped catalog relation (`source-dependency`).
    let split_q = "\
let n = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let p = select source, target, span from \"source-dependency\";
let joined = select l.id, l.file, l.span, r.target from n as l join p as r on l.file = r.source;
emit joined subject \"file\" key(\"span\");";
    let split_plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("cut-split", split_q)],
        hosted: &hosted,
        declared: &[],
        kinds: &kinds,
    });
    assert!(
        split_plan.unplanned.is_empty(),
        "{:?}",
        split_plan.unplanned
    );
    let RuleCut::Split(cut) = &split_plan.rules[0].cut else {
        panic!("expected RuleCut::Split, got {:?}", split_plan.rules[0].cut);
    };
    assert!(
        !cut.crossing.is_empty(),
        "split cut must cross at least one step"
    );
    assert_eq!(cut.emit, StepScope::CrossFile);
}

#[test]
fn cut_contract_and_cutting_columns_and_keys() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let hosted = vec![project_hosted("ext-tags")];

    // Cross-file reader only reads `file` and `span` from the per-file step (not `id` or `text`).
    let query = "\
let n = select id, file, span, text from \"syntax-tree\" where kind = \"alpha-root\";
let p = select source, target, span from \"source-dependency\";
let joined = select l.file, l.span, r.target from n as l join p as r on l.file = r.source;
emit joined subject \"file\" key(\"span\");";
    let plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("cut-cols", query)],
        hosted: &hosted,
        declared: &[],
        kinds: &kinds,
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    let RuleCut::Split(cut) = &plan.rules[0].cut else {
        panic!("expected Split cut");
    };
    assert_eq!(cut.steps.len(), plan.rules[0].steps.len());
    let [frontier] = cut.crossing.as_slice() else {
        panic!("expected one file-local crossing");
    };
    assert_eq!(
        frontier.columns.0.as_ref(),
        &[
            ryo_table::table::schema::ColumnNumber::from(1_u32),
            ryo_table::table::schema::ColumnNumber::from(2_u32)
        ]
    );
    assert!(
        matches!(frontier.subject, ryo_operators::prepare::types::SubjectScope::AdmittedBy(column) if u32::from(column) == 1)
    );
    assert_eq!(frontier.bound, CrossingBound::All);
    for crossing in &cut.crossing {
        assert!(!crossing.columns.0.is_empty());
        for key in &crossing.keys {
            let raw: &[u8] = TextBytes::from(&key.text).into();
            assert_ne!(raw, b"");
        }
        assert_ne!(crossing.shape.as_ref(), []);
    }
}

#[test]
fn rewrites_preserve_per_file_and_cross_file_scopes_and_demand() {
    let service = lower_fixture::lower_service();
    let kinds = cases::sample_kinds();
    let hosted = vec![project_hosted("ext-tags")];

    // Join on span alone across two per-file steps stays cross-file with unbounded demand.
    let span_join = "\
let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let b = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";
let j = select l.id, l.file, l.span from a as l join b as r on l.span = r.span;
emit j subject \"file\" key(\"span\");";
    let span_plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("span-join", span_join)],
        hosted: &hosted,
        declared: &[],
        kinds: &kinds,
    });
    assert!(span_plan.unplanned.is_empty(), "{:?}", span_plan.unplanned);
    if let RuleCut::Split(cut) = &span_plan.rules[0].cut {
        for crossing in &cut.crossing {
            assert_eq!(crossing.bound, CrossingBound::All);
        }
    }

    // Join on distinct key `id` of a per-file input stays per-file (`FileLocal`).
    let key_join = "\
let a = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";
let b = select id, file, span from \"syntax-tree\" where kind = \"alpha-item\";
let j = select l.id, l.file, l.span from a as l join b as r on l.id = r.id;
emit j subject \"file\" key(\"span\");";
    let key_plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("key-join", key_join)],
        hosted: &hosted,
        declared: &[],
        kinds: &kinds,
    });
    assert!(key_plan.unplanned.is_empty(), "{:?}", key_plan.unplanned);
    assert!(matches!(key_plan.rules[0].cut, RuleCut::FileLocal));
}

#[test]
fn fixture_partition_is_carried() {
    let service = setup::lower_with(
        Off,
        ryo_plan::lower::concepts::canonical::factory::new(Off),
        setup::passes(Off),
        AlwaysFileLocal,
    );
    let hosted = vec![project_hosted("ext-tags")];
    let project_q = "\
let p = select tag, group from \"ext-tags\" where tag = \"x\";
emit p subject \"tag\" key(\"group\");";
    let plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("carried-cut", project_q)],
        hosted: &hosted,
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
    assert!(matches!(plan.rules[0].cut, RuleCut::FileLocal));
    assert!(matches!(plan.rules[0].slice, RuleSlice::Unsliced));
}

#[test]
fn cut_distinguishes_base_scope_and_records_partition_point() {
    let log = TestEventLog::default();
    let service = setup::lower_with(
        Off,
        ryo_plan::lower::concepts::canonical::factory::new(Off),
        setup::passes(Off),
        setup::partition(log.clone()),
    );
    let proj_q = "\
let d = select source, target, span from \"source-dependency\";
emit d subject \"source\" key(\"span\");";
    let plan_local = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack(
            "scope-local",
            FILE_LOCAL_SYNTAX_QUERY,
        )],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    let plan_proj = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("scope-proj", proj_q)],
        hosted: &[],
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(matches!(plan_local.rules[0].cut, RuleCut::FileLocal));
    assert!(matches!(plan_proj.rules[0].cut, RuleCut::ProjectOnly));
    assert_eq!(
        plan_local.rules[0].scopes,
        vec![StepScope::PerFile; plan_local.rules[0].steps.len()]
    );
    assert_eq!(
        plan_proj.rules[0].scopes,
        vec![StepScope::CrossFile; plan_proj.rules[0].steps.len()]
    );
    let partition_enters = log
        .events()
        .iter()
        .filter(|ev| matches!(ev, LogEvent::Enter(name) if name == "plan.partition"))
        .count();
    assert_eq!(partition_enters, 2);
    let recorded: Vec<_> = log
        .events()
        .into_iter()
        .filter_map(|event| {
            if let LogEvent::Leave { point, counts } = event
                && point == "plan.partition"
            {
                Some(counts)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        recorded,
        vec![vec![("rows_in".to_owned(), 2), ("rows_out".to_owned(), 0)]; 2]
    );
}

/// Partitioner wrapper verifying expansion read helpers during `PartitionServicePort::cut`.
struct ProvenanceCheck;

impl PartitionServicePort for ProvenanceCheck {
    fn cut(&self, steps: &Steps, rule: RuleOrdinal) -> PartitionedRule {
        let emit_info = &steps[rule];
        if let RuleEmit::Written(entry) = emit_info {
            assert!(matches!(steps[Emitted(entry.step)], Presence::Present));
            let _readers = &steps[Readers(entry.step)];
            let base_uses = &steps[BaseUses(StepNumber::from(0_usize))];
            assert!(base_uses.iter().any(|base| matches!(
                base,
                BaseUse::Catalog { .. }
                    | BaseUse::Hosted { .. }
                    | BaseUse::Declared(_)
                    | BaseUse::Observation(_)
            )));
        }
        setup::partition(Off).cut(steps, rule)
    }
}

#[test]
fn cut_provenance_inspects_bases_and_emits() {
    let hosted = vec![HostedRelation {
        name: HostRelationName::from(String::from("hosted-file-table")),
        columns: vec![
            HostedColumn {
                name: HostColumnName::from(String::from("file")),
                kind: HostKind::File,
            },
            HostedColumn {
                name: HostColumnName::from(String::from("tag")),
                kind: HostKind::Text,
            },
        ],
    }];
    let _unused_hosted_num = HostedNumber::from(0_u32);
    let service = setup::lower_with(
        Off,
        ryo_plan::lower::concepts::canonical::factory::new(Off),
        setup::passes(Off),
        ProvenanceCheck,
    );
    let query = "\
let h = select file, tag from \"hosted-file-table\";
emit h subject \"file\" key(\"tag\");";
    let plan = service.lower(LowerRequest {
        packs: &[lower_fixture::single_pack("prov", query)],
        hosted: &hosted,
        declared: &[],
        kinds: &cases::sample_kinds(),
    });
    assert!(plan.unplanned.is_empty(), "{:?}", plan.unplanned);
}

#[test]
fn partition_contract() {
    check(&super::factory::new(
        setup::columns(Off),
        Off,
        setup::locality(Off),
        setup::anchors(Off),
        setup::crossings(Off),
    ));
}

fn check(service: &impl PartitionServicePort) {
    let pack = lower_fixture::single_pack("file-local", FILE_LOCAL_SYNTAX_QUERY);
    let expanded =
        setup::expansion(setup::relations(Off), setup::operators(Off), Off).expand(ExpandRequest {
            pack: &pack,
            hosted: &[],
            declared: &[],
            bound_observations: &[],
        });
    assert_eq!(
        service.cut(&expanded.steps, RuleOrdinal::from(0_u32)),
        PartitionedRule::from(PartitionedRuleData {
            cut: RuleCut::FileLocal,
            slice: RuleSlice::Unsliced,
            scopes: vec![StepScope::PerFile; expanded.steps[..].len()]
        })
    );
}
