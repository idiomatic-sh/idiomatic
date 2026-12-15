//! Unit tests for pure request admission.

use super::errors::AdmitError;
use super::service::{
    AdmissionGroups, assign_rule_ordinals, classify_rule_refusal, parameter_value_to_constant,
    resolve_observations, resolve_source_language, validate_host_relations,
};
use super::types::{
    AdmittedRuleSpec, FlagState, HostCell, HostNumber, HostRelation, HostRow, HostRowNumber,
    HostText, ObservationBinding, ParameterCell, ParameterNumber, ParameterNumbers, ParameterTable,
    ParameterText, ParameterValue, ProducerSelection, QueryApplicability, RefusalDisposition,
    SlotHosted, SlotIndex, SourceLanguage,
};
use ryo_language::FilePath;
use ryo_operators::{PlanConstant, PlanNumber, WholeNumber};
use ryo_plan::{
    lower::errors::PlanError,
    lower::types::{RuleId, UnknownKind, WrittenText},
};
use ryo_programs::RuleRefusal;
use ryo_relations::description::types::{
    HostColumnName, HostKind, HostRelationName, HostedColumn, KindWord,
};
use ryo_ryoql::{ObservationName, QueryView, RyoQlQuery};
use ryo_table::table::types::{ColumnName, Count};
use std::collections::BTreeMap;

/// Builds a valid standalone query for admission tests.
fn sample_query() -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(
        "let x = select path from \"filesystem.file\"; emit x subject \"path\" key(\"path\");",
    ))
    .expect("sample query must parse")
}

/// Builds a valid rule identifier for tests.
fn rule_id(name: &str) -> RuleId {
    RuleId::try_from(WrittenText::from(name.to_owned())).expect("rule id must be valid")
}

/// Builds a sample rule spec with defaults.
fn rule_spec(name: &str) -> AdmittedRuleSpec {
    AdmittedRuleSpec {
        id: rule_id(name),
        query: sample_query(),
        applicability: QueryApplicability::Always,
        parameters: BTreeMap::new(),
        observations: Vec::new(),
        include_patterns: Vec::new(),
        exclude_patterns: Vec::new(),
    }
}

#[test]
fn validates_host_relations_and_rejects_duplicate_width_and_kind_mismatches() {
    let valid = HostRelation {
        name: HostRelationName::from("facts".to_owned()),
        columns: vec![
            HostedColumn {
                name: HostColumnName::from("path".to_owned()),
                kind: HostKind::File,
            },
            HostedColumn {
                name: HostColumnName::from("count".to_owned()),
                kind: HostKind::Number,
            },
            HostedColumn {
                name: HostColumnName::from("tag".to_owned()),
                kind: HostKind::Text,
            },
        ],
        rows: vec![HostRow {
            cells: vec![
                HostCell::File(FilePath::from("a/b.txt".to_owned())),
                HostCell::Number(HostNumber::from(3_i64)),
                HostCell::Text(HostText::from("ok")),
            ],
        }],
    };
    let validated = validate_host_relations(core::slice::from_ref(&valid))
        .expect("valid host relation must pass");
    assert_eq!(
        validated.len(),
        1_usize,
        "valid host relation returns one schema"
    );

    let duplicate = validate_host_relations(&[valid.clone(), valid.clone()]);
    assert_eq!(
        duplicate,
        Err(AdmitError::DuplicateHostRelation {
            name: HostRelationName::from("facts".to_owned()),
        }),
        "duplicate host relation names must be rejected"
    );

    let mut bad_width = valid.clone();
    bad_width.rows = vec![HostRow {
        cells: vec![HostCell::Number(HostNumber::from(1_i64))],
    }];
    assert_eq!(
        validate_host_relations(&[bad_width]),
        Err(AdmitError::HostRowWidth {
            relation: HostRelationName::from("facts".to_owned()),
            row: HostRowNumber::from(0_usize),
            expected: Count::from(3_usize),
            given: Count::from(1_usize),
        }),
        "mismatched row width must be rejected"
    );

    let mut bad_kind = valid;
    bad_kind.rows = vec![HostRow {
        cells: vec![
            HostCell::Number(HostNumber::from(7_i64)),
            HostCell::Number(HostNumber::from(3_i64)),
            HostCell::Text(HostText::from("ok")),
        ],
    }];
    assert_eq!(
        validate_host_relations(&[bad_kind]),
        Err(AdmitError::HostCellKind {
            relation: HostRelationName::from("facts".to_owned()),
            row: HostRowNumber::from(0_usize),
            column: HostColumnName::from("path".to_owned()),
            expected: HostKind::File,
        }),
        "mismatched cell kind must be rejected"
    );
}

#[test]
fn partitions_compatible_groups_in_first_occurrence_order() {
    let shape_a = validate_host_relations(&[HostRelation {
        name: HostRelationName::from("alpha".to_owned()),
        columns: vec![HostedColumn {
            name: HostColumnName::from("n".to_owned()),
            kind: HostKind::Number,
        }],
        rows: Vec::new(),
    }])
    .unwrap_or_default();
    let shape_b = validate_host_relations(&[HostRelation {
        name: HostRelationName::from("alpha".to_owned()),
        columns: vec![HostedColumn {
            name: HostColumnName::from("n".to_owned()),
            kind: HostKind::Text,
        }],
        rows: Vec::new(),
    }])
    .unwrap_or_default();

    let groups = AdmissionGroups::new(instrumentation::Off).partition_compatible_groups(&[
        SlotHosted {
            slot: SlotIndex::from(0_usize),
            hosted: shape_a.clone(),
        },
        SlotHosted {
            slot: SlotIndex::from(1_usize),
            hosted: shape_b,
        },
        SlotHosted {
            slot: SlotIndex::from(2_usize),
            hosted: shape_a,
        },
    ]);
    assert_eq!(groups.len(), 2_usize, "distinct shapes form two groups");
    assert_eq!(
        groups.first().map(|grp| grp.slots.clone()),
        Some(vec![SlotIndex::from(0_usize), SlotIndex::from(2_usize)]),
        "first group retains slots 0 and 2 in order"
    );
    assert_eq!(
        groups.get(1_usize).map(|grp| grp.slots.clone()),
        Some(vec![SlotIndex::from(1_usize)]),
        "second group retains slot 1"
    );
}

#[test]
fn resolves_observations_and_enforces_producer_compatibility() {
    let producer = rule_spec("prod");
    let mut consumer = rule_spec("cons");
    consumer.observations.push(ObservationBinding {
        name: ObservationName::from("suppression_matches".to_owned()),
        output: ObservationName::from("noqa_matches".to_owned()),
        columns: vec![ColumnName::from("path".to_owned())],
        producers: ProducerSelection::Named(vec![rule_id("prod")]),
    });
    let rules = vec![producer, consumer];
    let ordinals = assign_rule_ordinals(&rules);
    let resolved =
        resolve_observations(&rules, &ordinals).expect("compatible producer must resolve");
    assert_eq!(
        resolved[1][0].name,
        ObservationName::from("suppression_matches".to_owned())
    );
    assert_eq!(resolved[1][0].producers.len(), 1);
    assert_eq!(
        resolved[1][0].producers[0].output,
        ObservationName::from("noqa_matches".to_owned()),
        "named producer must wire binding.output rather than consumer binding.name"
    );

    let mut all_consumer = rule_spec("cons_all");
    all_consumer.observations.push(ObservationBinding {
        name: ObservationName::from("suppression_matches".to_owned()),
        output: ObservationName::from("noqa_matches".to_owned()),
        columns: vec![ColumnName::from("path".to_owned())],
        producers: ProducerSelection::All,
    });
    let all_rules = vec![rule_spec("prod"), all_consumer];
    let all_ordinals = assign_rule_ordinals(&all_rules);
    let all_resolved =
        resolve_observations(&all_rules, &all_ordinals).expect("all-producers binding resolves");
    assert_eq!(
        all_resolved[1][0].producers[0].output,
        ObservationName::from("noqa_matches".to_owned()),
        "ProducerSelection::All must wire binding.output rather than consumer binding.name"
    );

    let mut missing_consumer = rule_spec("cons");
    missing_consumer.observations.push(ObservationBinding {
        name: ObservationName::from("obs".to_owned()),
        output: ObservationName::from("obs".to_owned()),
        columns: vec![ColumnName::from("path".to_owned())],
        producers: ProducerSelection::Named(vec![rule_id("absent")]),
    });
    let missing_rules = vec![missing_consumer];
    let missing_ordinals = assign_rule_ordinals(&missing_rules);
    let err = resolve_observations(&missing_rules, &missing_ordinals);
    assert_eq!(
        err,
        Err(AdmitError::ObservationBindings {
            reason: HostText::from("cons: missing producer absent"),
        }),
        "missing producer must report diagnostic"
    );
}

#[test]
fn converts_parameter_values_and_classifies_refusals() {
    let mut table = ParameterTable::default();
    let _prev = table.entries.insert(
        ColumnName::from("flag".to_owned()),
        ParameterCell::Flag(FlagState::Raised),
    );
    let _prev_num = table.entries.insert(
        ColumnName::from("num".to_owned()),
        ParameterCell::Number(ParameterNumber::from(42_i64)),
    );
    let _prev_txt = table.entries.insert(
        ColumnName::from("txt".to_owned()),
        ParameterCell::Text(ParameterText::from("hello")),
    );
    let list_val = ParameterValue::Numbers(ParameterNumbers(vec![ParameterNumber::from(7_i64)]));
    assert_eq!(
        parameter_value_to_constant(&list_val),
        PlanConstant::List(vec![PlanConstant::Number(PlanNumber::Whole(
            WholeNumber::from(7_i64)
        ))]),
        "numbers parameter must lower to constant list"
    );
    let tables_val = ParameterValue::Tables(vec![table]);
    assert!(
        matches!(parameter_value_to_constant(&tables_val), PlanConstant::List(items) if items.len() == 1_usize),
        "tables parameter must lower to constant list of maps"
    );

    let unknown = RuleRefusal::Plan(PlanError::UnknownKind(UnknownKind {
        word: KindWord::from("bogus".to_owned()),
        languages: Vec::new(),
    }));
    assert!(
        matches!(
            classify_rule_refusal(&unknown),
            RefusalDisposition::UnknownKind { .. }
        ),
        "unknown kind must map directly to UnknownKind disposition"
    );

    let unlinked: &[ryo_language::LanguageConnection<instrumentation::Off>] = &[];
    let missing_lang = resolve_source_language(
        &SourceLanguage::Named(ryo_relations::description::types::LanguageName::from(
            "missing".to_owned(),
        )),
        unlinked,
    );
    assert!(
        matches!(missing_lang, Err(AdmitError::SourceLanguage { .. })),
        "unlinked named source language must return AdmitError::SourceLanguage"
    );
}
