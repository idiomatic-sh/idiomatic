//! Shared behavioral contract every `load` adapter and fake must pass.
use super::super::interface::LoadOutboundPort;
use super::super::types::{LoadGroup, LoadGroups, LoadPack, LoadRule};
use ryo_operators::RuleOrdinal;
use ryo_plan::lower::types::{RuleId, RuleRole, WrittenText};
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_ryoql::{QueryView, RuleText, RyoQlQuery};

/// Verifies group-count preservation and empty-envelope handling for any `LoadOutboundPort`.
pub(crate) fn check(adapter: &impl LoadOutboundPort) {
    let empty = adapter.load(LoadGroups { groups: &[] });
    assert!(
        empty.is_empty(),
        "empty LoadGroups must yield zero LoadedRules"
    );

    let dummy_query = RyoQlQuery::try_from(QueryView::from(
        "let rows = select id from \"syntax-tree\";\nemit rows subject id key(id);",
    ))
    .expect("valid query");
    let catalog = ryo_ql_syntax::modules(&dummy_query);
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
        "LoadOutboundPort must return one LoadedRules per input LoadGroup in order"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
