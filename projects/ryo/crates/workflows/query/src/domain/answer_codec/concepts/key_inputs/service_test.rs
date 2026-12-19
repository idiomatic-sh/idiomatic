//! Unit tests for `catalog_digest` memoization and scope/admission key stability.
use super::interface::KeyInputsServicePort;
use super::types::{ClosedInventoryKey, CorpusModeKey, ProjectKeyInputs, ProjectRepositoryKey};
use crate::domain::admit::types::{AdmittedRuleSpec, QueryApplicability};
use crate::domain::answer_codec::factory as answer_codec_factory;
use crate::domain::answer_codec::types::{ScopeLanguageSeed, SeedText};
use instrumentation::Off;
use ryo_language::author::types::{GivenProjectInventory, ProjectSearchScope};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::{
    CatalogIdentity, QueryBundle, QueryModuleCatalog, QueryModuleSource, RyoQlQuery,
};
use ryo_ryoql::ryo_ql_syntax::types::QueryModuleText;
use std::collections::BTreeMap;

/// Shared contract checker exercising catalog digesting, rule seeds, and admission keys.
fn check(key_inputs: &impl KeyInputsServicePort) {
    let modules: Vec<_> = (0_usize..16_usize)
        .map(|idx| {
            let id = format!("frag/mod_{idx:02}.ryoql");
            let body = format!("fragment f_{idx:02}(x) {{ select * from \"syntax-tree\"; }}");
            QueryModuleSource::try_from(QueryModuleText {
                id: QueryView::from(id.as_str()),
                text: QueryView::from(body.as_str()),
            })
            .expect("valid module source")
        })
        .collect();
    let shared_catalog = QueryModuleCatalog::try_from(modules).expect("valid module catalog");
    let expected_catalog_digest = key_inputs.catalog_digest(&shared_catalog);

    let specs: Vec<AdmittedRuleSpec> = (0_usize..100_usize)
        .map(|idx| {
            let root_id = format!("rules/R{idx:03}.ryoql");
            let root_text =
                format!("let r = select * from \"syntax-tree\" where kind == \"k_{idx}\"; emit r;");
            let query = RyoQlQuery::try_from(QueryBundle {
                id: QueryView::from(root_id.as_str()),
                text: QueryView::from(root_text.as_str()),
                catalog: &shared_catalog,
            })
            .expect("query with shared catalog");
            AdmittedRuleSpec {
                id: RuleId::try_from(WrittenText::from(format!("R{idx:03}"))).expect("rule id"),
                query,
                applicability: QueryApplicability::Always,
                parameters: BTreeMap::new(),
                observations: Vec::new(),
                include_patterns: Vec::new(),
                exclude_patterns: Vec::new(),
            }
        })
        .collect();

    assert_eq!(
        CatalogIdentity::from(<&QueryModuleCatalog>::from(&specs[0].query)),
        CatalogIdentity::from(<&QueryModuleCatalog>::from(&specs[99].query)),
        "cloned shared catalogs must share the same CatalogIdentity"
    );

    let rules: Vec<_> = specs
        .iter()
        .map(|spec| key_inputs.build_scope_rule(spec, expected_catalog_digest))
        .collect();
    assert_eq!(rules.len(), 100_usize);
    for seed in &rules {
        assert_eq!(seed.module_digest, expected_catalog_digest);
    }

    let languages = [ScopeLanguageSeed {
        name: SeedText::from("demo-lang"),
        build: SeedText::from("1.0"),
        configuration: SeedText::from("default"),
    }];
    let key_a = key_inputs.group_admission_key_from_rules(&rules, &[], &languages);
    let key_b = key_inputs.group_admission_key_from_rules(&rules, &[], &languages);
    assert_eq!(
        key_a, key_b,
        "identical rule seeds must produce the exact same group admission key"
    );
}

#[test]
fn hundred_rules_sharing_one_catalog_produce_identical_keys() {
    let key_inputs = super::factory::new(answer_codec_factory::new(Off), Off);
    check(&key_inputs);
}

#[test]
fn project_digest_includes_inventory_authority_and_walk_mode() {
    let inventory = GivenProjectInventory::default();
    let mut inputs = ProjectKeyInputs {
        repository: ProjectRepositoryKey::FromCorpus,
        inventory: ClosedInventoryKey::FromCorpus,
        given_project_inventory: &inventory,
        project_search_scope: &ProjectSearchScope::Undeclared,
        corpus_mode: CorpusModeKey::DiskWalked,
    };
    let key_inputs = super::factory::new(answer_codec_factory::new(Off), Off);
    let walked = key_inputs.digest_project_inputs(&inputs);
    // SHA-256 of three zero discriminants, zero u64 entry count, undeclared scope, walked mode.
    assert_eq!(
        walked.0,
        [
            156, 230, 196, 148, 254, 130, 70, 140, 226, 92, 48, 195, 10, 217, 122, 109, 177, 30,
            93, 34, 188, 172, 64, 185, 125, 240, 167, 35, 127, 124, 110, 172
        ]
    );
    inputs.inventory = ClosedInventoryKey::Listed(&[]);
    assert_ne!(walked, key_inputs.digest_project_inputs(&inputs));
    inputs.inventory = ClosedInventoryKey::FromCorpus;
    inputs.corpus_mode = CorpusModeKey::DiskListed;
    assert_ne!(walked, key_inputs.digest_project_inputs(&inputs));
}
