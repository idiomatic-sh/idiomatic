//! Unit tests for `catalog_digest` memoization and scope/admission key stability.

use super::service::{
    build_scope_rules, build_scope_rules_with, catalog_digest, group_admission_key,
    group_admission_key_from_rules,
};
use crate::domain::admit::types::{AdmittedRuleSpec, QueryApplicability};
use crate::domain::answer_codec::types::{ScopeLanguageSeed, SeedText};
use ryo_plan::lower::types::{RuleId, WrittenText};
use ryo_ryoql::QueryView;
use ryo_ryoql::ryo_ql_syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn hundred_rules_sharing_one_catalog_hash_catalog_once_with_identical_keys() {
    let modules = (0_usize..16_usize).map(|idx| {
        let id = format!("frag/mod_{idx:02}.ryoql");
        let body = format!("fragment f_{idx:02}(x) {{ select * from \"syntax-tree\"; }}");
        query_module_source_try_new(QueryView::from(id.as_str()), QueryView::from(body.as_str()))
            .expect("valid module source")
    });
    let shared_catalog = query_module_catalog_try_new(modules).expect("valid module catalog");
    let expected_catalog_digest = catalog_digest(&shared_catalog);

    let specs: Vec<AdmittedRuleSpec> = (0_usize..100_usize)
        .map(|idx| {
            let root_id = format!("rules/R{idx:03}.ryoql");
            let root_text =
                format!("let r = select * from \"syntax-tree\" where kind == \"k_{idx}\"; emit r;");
            let query = with_modules(
                QueryView::from(root_id.as_str()),
                QueryView::from(root_text.as_str()),
                &shared_catalog,
            )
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
        ryo_ryoql::ryo_ql_syntax::service::identity(ryo_ryoql::ryo_ql_syntax::service::modules(
            &specs[0].query
        )),
        ryo_ryoql::ryo_ql_syntax::service::identity(ryo_ryoql::ryo_ql_syntax::service::modules(
            &specs[99].query
        )),
        "cloned shared catalogs must share the same CatalogIdentity"
    );

    let hash_calls = AtomicUsize::new(0_usize);
    let memoized_rules = build_scope_rules_with(&specs, |catalog| {
        let _prev = hash_calls.fetch_add(1_usize, Ordering::Relaxed);
        catalog_digest(catalog)
    });
    assert_eq!(
        hash_calls.load(Ordering::Relaxed),
        1_usize,
        "100 rules sharing one QueryModuleCatalog must hash the catalog exactly once"
    );
    assert_eq!(memoized_rules.len(), 100_usize);
    for seed in &memoized_rules {
        assert_eq!(seed.module_digest, expected_catalog_digest);
    }

    let direct_rules = build_scope_rules(&specs);
    assert_eq!(memoized_rules, direct_rules);

    let languages = [ScopeLanguageSeed {
        name: SeedText::from("demo-lang"),
        build: SeedText::from("1.0"),
        configuration: SeedText::from("default"),
    }];
    let key_from_rules = group_admission_key_from_rules(&memoized_rules, &[], &languages);
    let key_direct = group_admission_key(&specs, &[], &languages);
    assert_eq!(
        key_from_rules, key_direct,
        "reused rule seeds must produce the exact same group admission key"
    );
}

#[test]
fn project_digest_includes_inventory_authority_and_walk_mode() {
    use super::service::ProjectHasher;
    use super::types::{ClosedInventoryKey, CorpusModeKey, ProjectKeyInputs, ProjectRepositoryKey};
    let inventory = ryo_language::GivenProjectInventory::default();
    let mut inputs = ProjectKeyInputs {
        repository: ProjectRepositoryKey::FromCorpus,
        inventory: ClosedInventoryKey::FromCorpus,
        given_project_inventory: &inventory,
        project_search_scope: &ryo_language::ProjectSearchScope::Undeclared,
        corpus_mode: CorpusModeKey::DiskWalked,
    };
    let hasher = ProjectHasher::new(instrumentation::Off);
    let walked = hasher.digest_project_inputs(&inputs);
    // SHA-256 of three zero discriminants, zero u64 entry count, undeclared scope, walked mode.
    assert_eq!(
        walked.0,
        [
            156, 230, 196, 148, 254, 130, 70, 140, 226, 92, 48, 195, 10, 217, 122, 109, 177, 30,
            93, 34, 188, 172, 64, 185, 125, 240, 167, 35, 127, 124, 110, 172
        ]
    );
    inputs.inventory = ClosedInventoryKey::Listed(&[]);
    assert_ne!(walked, hasher.digest_project_inputs(&inputs));
    inputs.inventory = ClosedInventoryKey::FromCorpus;
    inputs.corpus_mode = CorpusModeKey::DiskListed;
    assert_ne!(walked, hasher.digest_project_inputs(&inputs));
}
