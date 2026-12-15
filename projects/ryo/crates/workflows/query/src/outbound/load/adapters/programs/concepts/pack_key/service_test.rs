//! Sensitivity and determinism tests for [`PackKeyService::compute_group_key`].

use super::super::super::types::PackFileName;
use super::super::super::types::{PackVersion, VersionLabel};
use super::service::PackKey as _;
use super::service::PackKeyService;
use crate::outbound::load::types::{LoadGroup, LoadPack, LoadRule, PackBuildIdentity};
use ryo_operators::{LiteralText, ParameterName, PlanConstant, RuleOrdinal};
use ryo_plan::lower::types::{RuleId, RuleRole, WrittenText};
use ryo_programs::{LinkedLanguage, Parameter, RelationSupply, Supply};

use ryo_relations::{
    catalog::types::Relation,
    description::types::{
        HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation, KindVocabulary,
        KindWord, LanguageName,
    },
};
use ryo_ryoql::ryo_ql_syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new,
};
use ryo_ryoql::{QueryModuleCatalog, QueryText, QueryView, RuleText};

/// Published v1 format, pinned independently of the chosen encoder.
const V1: PackVersion = PackVersion {
    frame: VersionLabel(*b"RYPK\x01"),
    payload: VersionLabel(*b"PROG1"),
};

/// Builds a one-kind `LinkedLanguage` for sensitivity tests.
fn single_kind_lang(kind: &str) -> [LinkedLanguage; 1] {
    [LinkedLanguage {
        vocabulary: KindVocabulary {
            language: LanguageName::from("sample".to_owned()),
            kinds: vec![KindWord::from(kind.to_owned())],
            fields: Vec::new(),
            fixed: Vec::new(),
        },
        supplies: vec![RelationSupply {
            relation: Relation::SyntaxTree,
            supply: Supply::Tree,
        }],
        declares: Vec::new(),
    }]
}

/// Builds a one-column `HostedRelation` for sensitivity tests.
fn single_hosted(kind: HostKind) -> [HostedRelation; 1] {
    [HostedRelation {
        name: HostRelationName::from("h".to_owned()),
        columns: vec![HostedColumn {
            name: HostColumnName::from("c".to_owned()),
            kind,
        }],
    }]
}

/// Builds a one-module `QueryModuleCatalog` with body `body`.
fn single_module_catalog(body: &str) -> QueryModuleCatalog {
    query_module_catalog_try_new(vec![
        query_module_source_try_new(QueryView::from("m"), QueryView::from(body))
            .expect("valid mod"),
    ])
    .expect("valid catalog")
}

#[test]
fn group_key_is_deterministic_and_sensitive_to_build_and_pack_inputs() {
    let build_a = PackBuildIdentity::from("build-a");
    let build_b = PackBuildIdentity::from("build-b");
    let mod_a = single_module_catalog("let x = 1;");
    let mod_b = single_module_catalog("let x = 2;");
    let r_id = RuleId::try_from(WrittenText::from(String::from("r1"))).expect("rule id");
    let text_a = RuleText::Written(QueryText::from("let a = 1;".to_owned()));
    let text_b = RuleText::Written(QueryText::from("let a = 2;".to_owned()));
    let param_a = [Parameter {
        name: ParameterName::from("p".to_owned()),
        value: PlanConstant::Text(LiteralText::from("v1".to_owned())),
    }];
    let param_b = [Parameter {
        name: ParameterName::from("p".to_owned()),
        value: PlanConstant::Text(LiteralText::from("v2".to_owned())),
    }];
    let hosted_a = single_hosted(HostKind::Text);
    let lang_a = single_kind_lang("fn_item");

    let base_rules = [LoadRule {
        rule: &r_id,
        role: RuleRole::Emits,
        text: &text_a,
        parameters: &param_a,
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let base_packs = [LoadPack {
        modules: &mod_a,
        rules: &base_rules,
    }];
    let base_group = LoadGroup {
        packs: &base_packs,
        hosted: &hosted_a,
        languages: &lang_a,
    };

    let kit = instrumentation::recording::Recorder::default();
    let keys = PackKeyService::new(
        ryo_relations::CatalogService,
        ryo_relations::CatalogService,
        kit.clone(),
    );
    let key = |group: &LoadGroup<'_>| keys.compute_group_key(V1, &build_a, group);
    let k_base = key(&base_group);
    let snapshot = kit.snapshot().expect("closed key computation");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_query::outbound::load::adapters::programs::concepts::pack_key::service::compute_group_key"];
    assert_eq!(point.calls, 1_u64);
    assert_eq!(k_base, key(&base_group));
    assert_eq!(PackFileName::from(k_base).0.len(), 64_usize);
    assert_ne!(k_base, keys.compute_group_key(V1, &build_b, &base_group));

    let packs_mod_b = [LoadPack {
        modules: &mod_b,
        rules: &base_rules,
    }];
    assert_ne!(
        k_base,
        key(&LoadGroup {
            packs: &packs_mod_b,
            ..base_group
        })
    );

    let rules_text_b = [LoadRule {
        text: &text_b,
        ..base_rules[0]
    }];
    let packs_text_b = [LoadPack {
        modules: &mod_a,
        rules: &rules_text_b,
    }];
    assert_ne!(
        k_base,
        key(&LoadGroup {
            packs: &packs_text_b,
            ..base_group
        })
    );

    let rules_param_b = [LoadRule {
        parameters: &param_b,
        ..base_rules[0]
    }];
    let packs_param_b = [LoadPack {
        modules: &mod_a,
        rules: &rules_param_b,
    }];
    assert_ne!(
        k_base,
        key(&LoadGroup {
            packs: &packs_param_b,
            ..base_group
        })
    );
}

#[test]
fn group_key_is_sensitive_to_hosted_and_language_inputs() {
    let build = PackBuildIdentity::from("build-a");
    let catalog = single_module_catalog("let x = 1;");
    let r_id = RuleId::try_from(WrittenText::from(String::from("r1"))).expect("rule id");
    let text = RuleText::Written(QueryText::from("let a = 1;".to_owned()));
    let rules = [LoadRule {
        rule: &r_id,
        role: RuleRole::Emits,
        text: &text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let packs = [LoadPack {
        modules: &catalog,
        rules: &rules,
    }];
    let hosted_a = single_hosted(HostKind::Text);
    let hosted_b = single_hosted(HostKind::Number);
    let lang_a = single_kind_lang("fn_item");
    let lang_b = single_kind_lang("struct_item");

    let base_group = LoadGroup {
        packs: &packs,
        hosted: &hosted_a,
        languages: &lang_a,
    };
    let keys = PackKeyService::new(
        ryo_relations::CatalogService,
        ryo_relations::CatalogService,
        instrumentation::Off,
    );
    let k_base = keys.compute_group_key(V1, &build, &base_group);
    assert_ne!(
        k_base,
        keys.compute_group_key(
            V1,
            &build,
            &LoadGroup {
                hosted: &hosted_b,
                ..base_group
            }
        )
    );
    assert_ne!(
        k_base,
        keys.compute_group_key(
            V1,
            &build,
            &LoadGroup {
                languages: &lang_b,
                ..base_group
            }
        )
    );
}
