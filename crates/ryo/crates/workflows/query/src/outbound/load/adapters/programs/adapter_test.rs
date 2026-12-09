//! Contract, group-order forwarding, and instrumentation proofs for [`LoadProgramsAdapter`].

use super::adapter::LoadProgramsAdapter;
use crate::outbound::cache::fixtures::fake::NoopInstruments;
use crate::outbound::load::factory::programs as programs_factory;
use crate::outbound::load::fixtures::contract::check;
use crate::outbound::load::fixtures::fake::empty_loaded_rules;
use crate::outbound::load::interface::LoadPort as _;
use crate::outbound::load::types::{LoadGroup, LoadGroups, LoadPack, LoadPoint, LoadRule};
use instrumentation::PointName;
use instrumentation::recording::Recorder;
use ryo_operators::RuleOrdinal;
use ryo_plan::{RuleId, RuleRole, WrittenText};
use ryo_programs::{Load, LoadRequest, LoadedRules};
use ryo_relations::{HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation};
use ryo_ryoql::syntax::service::modules;
use ryo_ryoql::{QueryView, RuleText, RyoQlQuery};
use std::sync::{Arc, Mutex, PoisonError};

/// Captured hosted relation names and rule ordinals from one forwarded `LoadRequest`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SeenGroup {
    /// Hosted relation names forwarded in this group.
    hosted: Vec<String>,
    /// Rule ordinals forwarded in this group.
    ordinals: Vec<RuleOrdinal>,
}

/// Local mock of `ryo_programs::Load` recording each forwarded group's hosted names and ordinals.
#[derive(Clone, Default)]
struct MockLoad {
    /// Captured groups in call order.
    seen: Arc<Mutex<Vec<SeenGroup>>>,
}

impl Load for MockLoad {
    fn load(&self, request: LoadRequest<'_>) -> LoadedRules {
        let hosted: Vec<String> = request
            .hosted
            .iter()
            .map(|rel| rel.name.as_ref().to_owned())
            .collect();
        let ordinals: Vec<RuleOrdinal> = request
            .packs
            .iter()
            .flat_map(|pack| pack.rules.iter().map(|rule| rule.ordinal))
            .collect();
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(SeenGroup { hosted, ordinals });
        empty_loaded_rules()
    }
}

/// Builds one single-column [`HostedRelation`] for forwarding tests.
fn hosted_relation(name: &str, kind: HostKind) -> HostedRelation {
    HostedRelation {
        name: HostRelationName::from(String::from(name)),
        columns: vec![HostedColumn {
            name: HostColumnName::from(String::from("col")),
            kind,
        }],
    }
}

#[test]
fn passes_contract() {
    let adapter = LoadProgramsAdapter::new(MockLoad::default(), NoopInstruments);
    check(&adapter);

    let built = programs_factory(MockLoad::default(), NoopInstruments);
    check(&built);
}

#[test]
fn forwards_groups_in_order_and_records_points() {
    let mock = MockLoad::default();
    let recorder = Recorder::default();
    let metered = LoadProgramsAdapter::new(mock.clone(), recorder.clone());

    let empty = metered.load(LoadGroups { groups: &[] });
    assert!(empty.is_empty());
    assert!(
        mock.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty(),
        "empty envelope must not invoke loader"
    );

    let dummy_query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select id from \"syntax-tree\";\nemit rows subject id key(id);",
    ))
    .expect("valid query");
    let catalog = modules(&dummy_query);
    let first_id =
        RuleId::try_from(WrittenText::from(String::from("rule-one"))).expect("valid rule id");
    let second_id =
        RuleId::try_from(WrittenText::from(String::from("rule-two"))).expect("valid rule id");
    let text = RuleText::Missing;
    let first_rules = [LoadRule {
        rule: &first_id,
        role: RuleRole::Emits,
        text: &text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let second_rules = [LoadRule {
        rule: &second_id,
        role: RuleRole::Observed,
        text: &text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(1_u32),
        tables: &[],
    }];
    let first_packs = [LoadPack {
        modules: catalog,
        rules: &first_rules,
    }];
    let second_packs = [LoadPack {
        modules: catalog,
        rules: &second_rules,
    }];
    let host_a = [hosted_relation("host_a", HostKind::Text)];
    let host_b = [hosted_relation("host_b", HostKind::Number)];
    let groups = [
        LoadGroup {
            packs: &first_packs,
            hosted: &host_a,
            languages: &[],
        },
        LoadGroup {
            packs: &second_packs,
            hosted: &host_b,
            languages: &[],
        },
    ];

    let loaded = metered.load(LoadGroups { groups: &groups });
    assert_eq!(loaded.len(), 2_usize);

    let captured = mock.seen.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(
        *captured,
        vec![
            SeenGroup {
                hosted: vec![String::from("host_a")],
                ordinals: vec![RuleOrdinal::from(0_u32)],
            },
            SeenGroup {
                hosted: vec![String::from("host_b")],
                ordinals: vec![RuleOrdinal::from(1_u32)],
            },
        ]
    );
    drop(captured);

    let snapshot = recorder.snapshot().expect("snapshot succeeds");
    let has_point = |point: LoadPoint| {
        let name: &str = PointName::from(point).into();
        snapshot
            .threads
            .values()
            .any(|thread| thread.points.contains_key(name))
    };
    assert!(has_point(LoadPoint::Groups));
    assert!(has_point(LoadPoint::Group));
}
