//! Unit tests for `PartialRelation`, `PartialRead`, and `FileAnswers::clear`.
use super::interface::OutcomesServicePort;
use super::types::QueuedFrontiers;
use super::types::{CutCarry, FrontierScope, QueuedFrontierKind};
use crate::answers::types::RowKeeping;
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
use crate::scan::types::{EnabledRule, FileLanguage, RequestPlace, ScanCounters, SyntaxGate};
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

#[test]
fn partial_relation_and_read_variants_distinguish_catalog_and_named() {
    let catalog = PartialRead {
        relation: PartialRelation::Catalog(Relation::FilesystemLine),
        cause: PartialCause::from("read failed".to_owned()),
        lacking: Missing::Any,
    };
    assert_eq!(
        catalog.relation,
        PartialRelation::Catalog(Relation::FilesystemLine)
    );

    let named_name = RelationName::from("custom.fact".to_owned());
    let named = PartialRead {
        relation: PartialRelation::Named(named_name.clone()),
        cause: PartialCause::from("provider failed".to_owned()),
        lacking: Missing::Any,
    };
    assert_eq!(named.relation, PartialRelation::Named(named_name));
}

#[test]
fn file_answers_clear_empties_rules_preserving_capacity() {
    let mut answers = FileAnswers::<<Store as Tables>::Answers>::default();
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
    answers.rules.clear();
    assert!(answers.rules.is_empty());
    assert!(answers.rules.capacity() >= cap_before);
}

#[test]
fn rule_count_conversion_roundtrips() {
    let count = RuleCount::from(2_u64);
    assert_eq!(u64::from(count), 2_u64);
}

fn check(service: &impl OutcomesServicePort) {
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
    let mut queued = QueuedFrontiers::default();
    let mut counters = ScanCounters::default();
    for _ in 0_usize..2_usize {
        assert_eq!(
            service.finish_cut_rule_frontier(
                &enabled,
                group,
                CutCarry::Empty,
                crate::completeness::types::RulePartials::default(),
                &mut queued,
                &mut counters
            ),
            Ok(crate::completeness::types::RulePartials::default())
        );
    }
    assert_eq!(queued.0.len(), 1);
    assert_eq!(queued.0[0].group, FrontierScope::Unscoped);
    assert_eq!(queued.0[0].request, enabled.request);
    let evidence = vec![PartialRead {
        relation: PartialRelation::Catalog(Relation::FilesystemLine),
        cause: PartialCause::from("missing".to_owned()),
        lacking: Missing::Any,
    }];
    assert_eq!(
        service.finish_cut_rule_frontier(
            &enabled,
            group,
            CutCarry::Empty,
            crate::completeness::types::RulePartials(evidence.clone()),
            &mut queued,
            &mut counters
        ),
        Ok(crate::completeness::types::RulePartials(evidence.clone()))
    );
    assert_eq!(queued.0.len(), 2);
    assert_eq!(queued.0[1].group, FrontierScope::Group(group));
    assert!(
        matches!(&queued.0[1].kind,QueuedFrontierKind::Empty {partial} if *partial == evidence)
    );
    assert_eq!(u64::from(counters.empty), 3);
}

#[test]
fn publish_empty_witness_once_and_preserve_partial_evidence() {
    check(&super::factory::new(Off));
}
