//! Unit tests for `PartialRelation`, `PartialRead`, and `FileAnswers::clear`.
use super::service;
use crate::scan::errors::PartialCause;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::BindingPlace;
use crate::scan::types::FileAnswers;
use crate::scan::types::PartialRead;
use crate::scan::types::PartialRelation;
use crate::scan::types::RuleAnswer;
use crate::scan::types::RuleCount;
use crate::scan::types::RuleOutcome;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_table::table::types::Count;

#[test]
fn partial_relation_and_read_accessors_distinguish_catalog_and_named() {
    let catalog = PartialRead::catalog(
        Relation::FilesystemLine,
        PartialCause::from("read failed".to_owned()),
        Missing::Any,
    );
    assert_eq!(catalog.catalog_relation(), Some(Relation::FilesystemLine));
    assert_eq!(catalog.named_relation(), None);
    assert_eq!(
        catalog.relation,
        PartialRelation::Catalog(Relation::FilesystemLine)
    );

    let named_name = RelationName::from("custom.fact".to_owned());
    let named = PartialRead::named(
        named_name.clone(),
        PartialCause::from("provider failed".to_owned()),
        Missing::Any,
    );
    assert_eq!(named.catalog_relation(), None);
    assert_eq!(named.named_relation(), Some(&named_name));
    assert_eq!(named.relation, PartialRelation::Named(named_name));
}

#[test]
fn file_answers_clear_empties_rules_preserving_capacity() {
    let mut answers = FileAnswers::<Store>::default();
    answers.rules.push(RuleOutcome {
        binding: BindingPlace(Count::from(0_usize)),
        answer: RuleAnswer::Empty {
            partial: Vec::new(),
        },
    });
    answers.rules.push(RuleOutcome {
        binding: BindingPlace(Count::from(1_usize)),
        answer: RuleAnswer::Empty {
            partial: Vec::new(),
        },
    });
    let cap_before = answers.rules.capacity();
    answers.clear();
    assert!(answers.rules.is_empty());
    assert!(answers.rules.capacity() >= cap_before);
}

#[test]
fn inc_rule_increments_monotonically() {
    let mut count = RuleCount::from(0_u64);
    service::inc_rule(&mut count);
    service::inc_rule(&mut count);
    assert_eq!(count, RuleCount::from(2_u64));
}
