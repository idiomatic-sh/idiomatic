//! Unit tests for `PartialRelation`, `PartialRead`, and `FileAnswers::clear`.
use super::interface::OutcomesServicePort as _;
use super::types::{CutCarry, QueuedFrontierKind};
use crate::file_visit::types::GroupKey;
use crate::scan::errors::PartialCause;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::BindingPlace;
use crate::scan::types::FileAnswers;
use crate::scan::types::PartialRead;
use crate::scan::types::PartialRelation;
use crate::scan::types::RuleAnswer;
use crate::scan::types::RuleCount;
use crate::scan::types::RuleOutcome;
use crate::scan::types::{
    EnabledRule, FileLanguage, RequestPlace, RowKeeping, ScanCounters, SyntaxGate,
};
use instrumentation::Off;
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
    count.increment();
    count.increment();
    assert_eq!(count, RuleCount::from(2_u64));
}

#[test]
fn publish_empty_witness_once_and_preserve_partial_evidence() {
    let service = super::factory::new(Off);
    let enabled = EnabledRule {
        binding: BindingPlace(Count::from(1_usize)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(4_u32),
    };
    let group = GroupKey {
        load: Count::from(2_usize),
        language: FileLanguage::Unclaimed,
    };
    let mut queued = Vec::new();
    let mut counters = ScanCounters::default();
    for _ in 0..2 {
        assert_eq!(
            service.finish_cut_rule_frontier(
                &enabled,
                group,
                CutCarry::Empty,
                Vec::new(),
                &mut queued,
                &mut counters
            ),
            Ok(Vec::new())
        );
    }
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].group, None);
    assert_eq!(queued[0].request, enabled.request);
    let evidence = vec![PartialRead::catalog(
        Relation::FilesystemLine,
        PartialCause::from("missing".to_owned()),
        Missing::Any,
    )];
    assert_eq!(
        service.finish_cut_rule_frontier(
            &enabled,
            group,
            CutCarry::Empty,
            evidence.clone(),
            &mut queued,
            &mut counters
        ),
        Ok(evidence.clone())
    );
    assert_eq!(queued.len(), 2);
    assert_eq!(queued[1].group, Some(group));
    assert!(matches!(&queued[1].kind,QueuedFrontierKind::Empty {partial} if partial == &evidence));
    assert_eq!(u64::from(counters.empty), 3);
}
