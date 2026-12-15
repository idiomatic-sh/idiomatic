//! Unit tests for `outcomes` types: `PartialRead`, `FileAnswers`, and counter defaults.

use super::types::{
    BindingPlace, FileAnswers, OpenCounters, PartialRead, RuleAnswer, RuleCount, RuleOutcome,
    ScanCounters,
};
use crate::scan::errors::PartialCause;
use crate::scan::service_test::fake_store::Store;
use ryo_relations::{
    CatalogService, catalog::interface::Catalog as _, description::types::RelationName,
    row_writer::types::Missing,
};
use ryo_table::table::types::Count;

#[test]
fn partial_read_constructors_and_accessors() {
    let rel = CatalogService.all()[0];
    let cat = PartialRead::catalog(rel, PartialCause::from("part".to_owned()), Missing::Any);
    assert_eq!(cat.catalog_relation(), Some(rel));

    let named = PartialRead::named(
        RelationName::from("ext".to_owned()),
        PartialCause::from("missing".to_owned()),
        Missing::Any,
    );
    assert_eq!(named.catalog_relation(), None);
}

#[test]
fn file_answers_and_counters_behave_as_expected() {
    type TestStore = Store;
    let mut answers = FileAnswers::<TestStore>::default();
    answers.rules.push(RuleOutcome {
        binding: BindingPlace(Count::from(0_usize)),
        answer: RuleAnswer::Empty {
            partial: Vec::new(),
        },
    });
    assert_ne!(format!("{answers:?}"), "");
    assert_eq!(answers.rules.len(), 1_usize);
    answers.clear();
    assert!(answers.rules.is_empty());

    let rc = RuleCount::from(5_u64);
    assert_eq!(u64::from(rc), 5_u64);

    let sc = ScanCounters::default();
    assert_eq!(usize::from(sc.files_lent), 0_usize);
    let oc = OpenCounters::default();
    assert_eq!(usize::from(oc.requirement_bindings), 0_usize);
}
