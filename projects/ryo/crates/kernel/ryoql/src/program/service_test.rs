//! Preserve the distinction between written names and linked identities.
use super::interface::ProgramServicePort;
use crate::query_syntax::types::Expression;
use crate::query_syntax::types::SourceReference;
use crate::query_tokens::types::QueryView;
use crate::query_tokens::types::StepIdentified;
use crate::query_tokens::types::StepIdentity;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort as _;
use crate::ryo_ql_syntax::schema::CatalogDigest;
use crate::ryo_ql_syntax::schema::CatalogIdentity;
use crate::ryo_ql_syntax::schema::QueryModuleCatalog;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::collections::hash_map::DefaultHasher;
use std::hash::Hash as _;
use std::hash::Hasher as _;
use std::sync::Arc;

#[test]
fn source_names_keep_written_spelling_separate_from_definition_identity() {
    let kit = Recorder::default();
    let reader =
        crate::ryo_ql_syntax::factory::new(crate::cases_test::grammar(kit.clone()), kit.clone());
    let parsed = reader
        .read(QueryView::from(
            "let rows = select * from \"function\"; let copy = select * from rows; emit copy subject file key(span);",
        ))
        .expect("the query parses");
    let first =
        Option::<StepIdentity>::from(parsed.steps[0].name.1).expect("definition has identity");
    let second =
        Option::<StepIdentity>::from(parsed.steps[1].name.1).expect("definition has identity");
    let snapshot = kit.snapshot().expect("balanced assignment");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["ryo_ryoql::program::service::assign_root"].calls, 1);
    assert_eq!(u64::from(first), 0);
    assert_eq!(u64::from(second), 1);
    assert_eq!(parsed.steps[0].name.0.as_ref(), "rows");
    let Expression::Select(select) = &parsed.steps[1].expression else {
        panic!("the second step is a select");
    };
    let SourceReference::Step(reference) = &select.from.reference else {
        panic!("the second step reads the first step");
    };
    assert_eq!(reference.0.as_ref(), "rows");
    assert_eq!(Option::<StepIdentity>::from(reference.1), Some(first));
    assert_eq!(
        Option::<StepIdentity>::from(parsed.emit.step.1),
        Some(second)
    );
}

#[test]
fn sha256_matches_nist_standard_vectors() {
    let empty = CatalogDigest::from(QueryView::from(""));
    assert_eq!(
        empty.0,
        [
            0xe3b0_c442_98fc_1c14,
            0x9afb_f4c8_996f_b924,
            0x27ae_41e4_649b_934c,
            0xa495_991b_7852_b855,
        ]
    );
    let abc = CatalogDigest::from(QueryView::from("abc"));
    assert_eq!(
        abc.0,
        [
            0xba78_16bf_8f01_cfea,
            0x4141_40de_5dae_2223,
            0xb003_61a3_9617_7a9c,
            0xb410_ff61_f200_15ad,
        ]
    );
}

#[test]
fn module_index_uses_o1_digest_equality_and_preserves_ordering() {
    let hash_of = |value: &QueryModuleCatalog| {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    };

    let original = crate::cases_test::catalog(&[
        (
            "alpha",
            "output relation<file: file>; let rows = select * from \"function\"; return rows;",
        ),
        (
            "beta",
            "output relation<file: file>; let rows = select * from \"comment\"; return rows;",
        ),
    ]);
    let cloned = original.clone();
    assert!(Arc::ptr_eq(&original.index.modules, &cloned.index.modules));
    assert_eq!(original, cloned);
    assert_eq!(original.cmp(&cloned), std::cmp::Ordering::Equal);
    assert_eq!(hash_of(&original), hash_of(&cloned));
    assert_eq!(
        CatalogIdentity::from(&original),
        CatalogIdentity::from(&cloned)
    );

    let rebuilt = crate::cases_test::catalog(&[
        (
            "alpha",
            "output relation<file: file>; let rows = select * from \"function\"; return rows;",
        ),
        (
            "beta",
            "output relation<file: file>; let rows = select * from \"comment\"; return rows;",
        ),
    ]);
    assert!(!Arc::ptr_eq(
        &original.index.modules,
        &rebuilt.index.modules
    ));
    assert_eq!(original, rebuilt);
    assert_eq!(original.cmp(&rebuilt), std::cmp::Ordering::Equal);
    assert_eq!(hash_of(&original), hash_of(&rebuilt));

    let different = crate::cases_test::catalog(&[(
        "alpha",
        "output relation<file: file>; let rows = select * from \"comment\"; return rows;",
    )]);
    assert_ne!(original, different);
    assert_ne!(original.cmp(&different), std::cmp::Ordering::Equal);
}

fn check(service: &impl ProgramServicePort) {
    let mut program = crate::cases_test::parser()
        .read(crate::cases_test::ROOT.into())
        .expect("standalone");
    program.emit.step.1 = StepIdentified::Unassigned;
    service.assign_root(
        &mut program.steps,
        &mut program.emit.step,
        &mut program.observations,
    );
    assert_eq!(program.emit.step.1, StepIdentified::Assigned(0.into()));
}
#[test]
fn selected_service_contract() {
    check(&super::factory::new(Off));
}
