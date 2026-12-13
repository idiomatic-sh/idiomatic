//! Shared behavioral contract every `load` adapter and fake must pass.

use super::super::interface::LoadPort;
use super::super::types::{LoadGroup, LoadGroups, LoadPack, LoadRule};
use ryo_operators::RuleOrdinal;
use ryo_plan::{RuleId, RuleRole, WrittenText};
use ryo_ryoql::syntax::service::modules;
use ryo_ryoql::{QueryView, RuleText, RyoQlQuery};

/// Verifies group-count preservation and empty-envelope handling for any `LoadPort`.
pub(crate) fn check(adapter: &impl LoadPort) {
    let empty = adapter.load(LoadGroups { groups: &[] });
    assert!(
        empty.is_empty(),
        "empty LoadGroups must yield zero LoadedRules"
    );

    let dummy_query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select id from \"syntax-tree\";\nemit rows subject id key(id);",
    ))
    .expect("valid query");
    let catalog = modules(&dummy_query);
    let rule_id =
        RuleId::try_from(WrittenText::from(String::from("contract-rule"))).expect("valid rule id");
    let text = RuleText::Missing;
    let rules = [LoadRule {
        rule: &rule_id,
        role: RuleRole::Emits,
        text: &text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let packs = [LoadPack {
        modules: catalog,
        rules: &rules,
    }];
    let groups = [
        LoadGroup {
            packs: &packs,
            hosted: &[],
            languages: &[],
        },
        LoadGroup {
            packs: &[],
            hosted: &[],
            languages: &[],
        },
    ];
    let loaded = adapter.load(LoadGroups { groups: &groups });
    assert_eq!(
        loaded.len(),
        groups.len(),
        "LoadPort must return one LoadedRules per input LoadGroup in order"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}

/// Bind node and prefix conversion to the same format and recorder.
#[must_use = "keep the configured graph"]
pub(in crate::outbound::load) fn prepared_snapshots<I>(
    kit: I,
) -> impl ryo_operators::PreparedSnapshots + Clone + Send + Sync
where
    I: instrumentation::Instruments,
{
    let steps = ryo_operators::StepSnapshotService::new(kit.clone());
    let patterns = ryo_operators::PatternSnapshotService::new(kit.clone());
    let prefixes = ryo_operators::PrefixSnapshotService::new(steps.clone(), patterns, kit.clone());
    ryo_operators::PreparedSnapshotService::new(steps, prefixes, kit)
}
