//! Sensitivity and determinism tests for [`PackKeyServicePort::compute_group_key`].

use super::factory;
use super::interface::PackKeyServicePort;
use crate::cases_test::pack_cache::{self as fixtures, V1};
use crate::domain::pack_cache::types::{CachedPackRule, PackBuildIdentity, PackBundle, PackGroup};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_operators::compare::types::{LiteralText, PlanConstant};
use ryo_operators::operands::types::ParameterName;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::expansion::types::RuleRole;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_programs::load::types::{LinkedLanguage, Parameter, RelationSupply, Supply};
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, HostedRelation, KindVocabulary,
    KindWord, LanguageName,
};
use ryo_ryoql::parse::types::RuleText;
use ryo_ryoql::query_tokens::types::{QueryText, QueryView};
use ryo_ryoql::ryo_ql_syntax::schema::{QueryModuleCatalog, QueryModuleSource};
use ryo_ryoql::ryo_ql_syntax::types::QueryModuleText;

/// Builds a one-kind `LinkedLanguage` for sensitivity tests.
fn single_kind_lang(kind: &str) -> [LinkedLanguage; 1] {
    [LinkedLanguage {
        vocabulary: KindVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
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
    QueryModuleCatalog::try_from(vec![
        QueryModuleSource::try_from(QueryModuleText {
            id: QueryView::from("m"),
            text: QueryView::from(body),
        })
        .expect("valid mod"),
    ])
    .expect("valid catalog")
}

/// Verify the [`PackKeyServicePort`] contract against any conforming implementation.
fn check(keys: &impl PackKeyServicePort) {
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

    let base_rules = [CachedPackRule {
        rule: &r_id,
        role: RuleRole::Emits,
        text: &text_a,
        parameters: &param_a,
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let base_packs = [PackBundle {
        modules: &mod_a,
        rules: &base_rules,
    }];
    let base_group = PackGroup {
        packs: &base_packs,
        hosted: &hosted_a,
        languages: &lang_a,
    };

    let key = |group: &PackGroup<'_>| keys.compute_group_key(V1, &build_a, group);
    let k_base = key(&base_group);
    let mut current = V1;
    current.payload.0 = *b"PROG2";
    let previous = keys.compute_group_key(current, &build_a, &base_group);
    current.payload.0 = super::super::super::constants::V3_PAYLOAD;
    let current_key = keys.compute_group_key(current, &build_a, &base_group);
    assert_ne!(previous, current_key);
    assert_ne!(k_base, current_key);
    assert_eq!(k_base, key(&base_group));
    assert_eq!(blake3::hash(k_base.0.as_slice()).to_hex().len(), 64_usize);
    assert_ne!(k_base, keys.compute_group_key(V1, &build_b, &base_group));

    let packs_mod_b = [PackBundle {
        modules: &mod_b,
        rules: &base_rules,
    }];
    assert_ne!(
        k_base,
        key(&PackGroup {
            packs: &packs_mod_b,
            ..base_group
        })
    );

    let rules_text_b = [CachedPackRule {
        text: &text_b,
        ..base_rules[0]
    }];
    let packs_text_b = [PackBundle {
        modules: &mod_a,
        rules: &rules_text_b,
    }];
    assert_ne!(
        k_base,
        key(&PackGroup {
            packs: &packs_text_b,
            ..base_group
        })
    );

    let rules_param_b = [CachedPackRule {
        parameters: &param_b,
        ..base_rules[0]
    }];
    let packs_param_b = [PackBundle {
        modules: &mod_a,
        rules: &rules_param_b,
    }];
    assert_ne!(
        k_base,
        key(&PackGroup {
            packs: &packs_param_b,
            ..base_group
        })
    );
}

#[test]
fn group_key_is_deterministic_and_sensitive_to_build_and_pack_inputs() {
    let kit = Recorder::default();
    let keys = factory::new(fixtures::catalog(Off), fixtures::catalog(Off), kit.clone());
    check(&keys);
    let snapshot = kit.snapshot().expect("closed key computation");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_query::domain::pack_cache::concepts::pack_key::service::compute_group_key"];
    assert_eq!(point.calls, 8_u64);
}

#[test]
fn group_key_is_sensitive_to_hosted_and_language_inputs() {
    let build = PackBuildIdentity::from("build-a");
    let module_catalog = single_module_catalog("let x = 1;");
    let r_id = RuleId::try_from(WrittenText::from(String::from("r1"))).expect("rule id");
    let text = RuleText::Written(QueryText::from("let a = 1;".to_owned()));
    let rules = [CachedPackRule {
        rule: &r_id,
        role: RuleRole::Emits,
        text: &text,
        parameters: &[],
        observes: &[],
        ordinal: RuleOrdinal::from(0_u32),
        tables: &[],
    }];
    let packs = [PackBundle {
        modules: &module_catalog,
        rules: &rules,
    }];
    let hosted_a = single_hosted(HostKind::Text);
    let hosted_b = single_hosted(HostKind::Number);
    let lang_a = single_kind_lang("fn_item");
    let lang_b = single_kind_lang("struct_item");

    let base_group = PackGroup {
        packs: &packs,
        hosted: &hosted_a,
        languages: &lang_a,
    };
    let keys = factory::new(fixtures::catalog(Off), fixtures::catalog(Off), Off);
    let k_base = keys.compute_group_key(V1, &build, &base_group);
    let mut rooted = single_kind_lang("fn_item");
    rooted[0]
        .vocabulary
        .roots
        .push(KindWord::from("fn_item".to_owned()));
    assert_ne!(
        k_base,
        keys.compute_group_key(
            V1,
            &build,
            &PackGroup {
                languages: &rooted,
                ..base_group
            }
        )
    );
    assert_ne!(
        k_base,
        keys.compute_group_key(
            V1,
            &build,
            &PackGroup {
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
            &PackGroup {
                languages: &lang_b,
                ..base_group
            }
        )
    );
}
