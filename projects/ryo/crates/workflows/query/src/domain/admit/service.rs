//! Pure admission operations: host validation, compatible-group partitioning, observation
//! resolution, parameter conversion, source-language resolution, and refusal classification.
use super::constants::MISSING_PARAMETER_SUBSTR;
use super::errors::AdmitError;
use super::types::{
    AdmittedRuleSpec, ColumnSchemaEntry, CompatibleGroup, DiagnosticText, FlagState, HostCell,
    HostRelation, HostRowNumber, HostSchemaKey, HostText, ParameterCell, ParameterValue,
    ProducerCompatibility, ProducerSelection, QueryApplicability, RefusalDisposition,
    RelationSchemaEntry, ResolvedSourceLanguage, RuleOrdinalMap, SlotHosted, SourceLanguage,
};
use crate::domain::admit::types::AdmitPoint;
use instrumentation::Instruments;
use ryo_language::{LanguageConnection, LanguageNumber};
use ryo_operators::{
    ConstantEntry, ConstantEntryKey, LiteralText, PlanConstant, PlanNumber, RuleOrdinal,
    WholeNumber,
};
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::types::{ContextObservation, ObservationProducer, RuleId};
use ryo_programs::RuleRefusal;
use ryo_relations::description::types::{HostKind, HostedRelation};
use ryo_ryoql::ryo_ql_syntax::service as ryo_ql_syntax;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};

/// Validates a request's host relations for unique names, matching row widths, and matching cell
/// kinds, returning the validated [`HostedRelation`] declarations in input order.
///
/// # Errors
///
/// Returns [`AdmitError::DuplicateHostRelation`], [`AdmitError::HostRowWidth`], or
/// [`AdmitError::HostCellKind`] on the first schema violation.
pub fn validate_host_relations(
    relations: &[HostRelation],
) -> Result<Vec<HostedRelation>, AdmitError> {
    let mut seen: BTreeSet<HostText> = BTreeSet::new();
    let mut hosted = Vec::with_capacity(relations.len());

    for relation in relations {
        if !seen.insert(HostText::from(relation.name.as_ref())) {
            return Err(AdmitError::DuplicateHostRelation {
                name: relation.name.clone(),
            });
        }
        let expected_width = relation.columns.len();
        for (row_idx, row) in relation.rows.iter().enumerate() {
            if row.cells.len() != expected_width {
                return Err(AdmitError::HostRowWidth {
                    relation: relation.name.clone(),
                    row: HostRowNumber::from(row_idx),
                    expected: Count::from(expected_width),
                    given: Count::from(row.cells.len()),
                });
            }
            for (cell, column) in row.cells.iter().zip(relation.columns.iter()) {
                let matches = matches!(
                    (cell, column.kind),
                    (HostCell::File(_), HostKind::File)
                        | (HostCell::Number(_), HostKind::Number)
                        | (HostCell::Text(_), HostKind::Text)
                );
                if !matches {
                    return Err(AdmitError::HostCellKind {
                        relation: relation.name.clone(),
                        row: HostRowNumber::from(row_idx),
                        column: column.name.clone(),
                        expected: column.kind,
                    });
                }
            }
        }
        hosted.push(HostedRelation {
            name: relation.name.clone(),
            columns: relation.columns.clone(),
        });
    }

    Ok(hosted)
}

/// Computes the canonical [`HostSchemaKey`] for a validated set of host relation declarations.
#[must_use = "use the computed canonical host schema key to group compatible requests"]
pub(super) fn host_schema_key(hosted: &[HostedRelation]) -> HostSchemaKey {
    let mut relations: Vec<RelationSchemaEntry> = hosted
        .iter()
        .map(|relation| {
            let columns = relation
                .columns
                .iter()
                .map(|col| ColumnSchemaEntry {
                    name: HostText::from(col.name.as_ref()),
                    kind: col.kind,
                })
                .collect();
            RelationSchemaEntry {
                name: HostText::from(relation.name.as_ref()),
                columns,
            }
        })
        .collect();
    relations.sort_by(|left, right| left.name.cmp(&right.name));
    HostSchemaKey { relations }
}

/// Partitions validated request slots into compatible load groups in first-occurrence order.
#[must_use = "use the partitioned compatible groups to schedule rule loading"]
pub fn partition_compatible_groups(slot_hosted: &[SlotHosted]) -> Vec<CompatibleGroup> {
    let mut group_index_by_key: BTreeMap<HostSchemaKey, usize> = BTreeMap::new();
    let mut groups: Vec<CompatibleGroup> = Vec::new();

    for entry in slot_hosted {
        let key = host_schema_key(&entry.hosted);
        if let Some(&idx) = group_index_by_key.get(&key) {
            if let Some(group) = groups.get_mut(idx) {
                group.slots.push(entry.slot);
            }
        } else {
            let idx = groups.len();
            let _prev = group_index_by_key.insert(key.clone(), idx);
            groups.push(CompatibleGroup {
                key,
                hosted: entry.hosted.clone(),
                slots: vec![entry.slot],
            });
        }
    }

    groups
}

/// Resolves a request's [`SourceLanguage`] against linked language connections.
///
/// # Errors
///
/// Returns [`AdmitError::SourceLanguage`] when a named language is not present in `connections`.
pub fn resolve_source_language(
    requested: &SourceLanguage,
    connections: &[LanguageConnection],
) -> Result<ResolvedSourceLanguage, AdmitError> {
    match requested {
        SourceLanguage::Recognized => Ok(ResolvedSourceLanguage::Recognized),
        SourceLanguage::Named(name) => {
            for (idx, connection) in connections.iter().enumerate() {
                if connection.name().as_ref() == name.as_ref() {
                    let raw = u32::try_from(idx).unwrap_or(u32::MAX);
                    return Ok(ResolvedSourceLanguage::Fixed(LanguageNumber::from(raw)));
                }
            }
            Err(AdmitError::SourceLanguage { name: name.clone() })
        }
    }
}

/// Assigns deterministic zero-based [`RuleOrdinal`] values to a slice of rules.
#[must_use = "use the assigned rule ordinal map when resolving observations and loading rules"]
pub fn assign_rule_ordinals(rules: &[AdmittedRuleSpec]) -> RuleOrdinalMap {
    let mut ids = Vec::with_capacity(rules.len());
    let mut by_id = BTreeMap::new();
    for (idx, rule) in rules.iter().enumerate() {
        let ordinal = RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX));
        ids.push(rule.id.clone());
        let _prev = by_id.insert(rule.id.clone(), ordinal);
    }
    RuleOrdinalMap { ids, by_id }
}

/// Tests whether `producer` can legally feed an observation consumed by `consumer`.
fn producer_is_compatible(
    consumer: &AdmittedRuleSpec,
    producer: &AdmittedRuleSpec,
) -> ProducerCompatibility {
    let globs_match = consumer.include_patterns == producer.include_patterns
        && consumer.exclude_patterns == producer.exclude_patterns;
    let producer_self_contained =
        producer.parameters.is_empty() && producer.observations.is_empty();
    let modules_match =
        ryo_ql_syntax::modules(&consumer.query) == ryo_ql_syntax::modules(&producer.query);
    let applicability_compatible = producer.applicability == QueryApplicability::Always
        || producer.applicability == consumer.applicability;
    if globs_match && producer_self_contained && modules_match && applicability_compatible {
        ProducerCompatibility::Compatible
    } else {
        ProducerCompatibility::Incompatible
    }
}

/// Resolves every consumer rule's observation declarations against the request's candidate
/// producers in consumer and producer order.
///
/// # Errors
///
/// Returns [`AdmitError::ObservationBindings`] when a named producer is missing, incompatible, or
/// when an observation resolves to zero producers.
pub fn resolve_observations(
    rules: &[AdmittedRuleSpec],
    ordinals: &RuleOrdinalMap,
) -> Result<Vec<Vec<ContextObservation>>, AdmitError> {
    let by_id: BTreeMap<&RuleId, &AdmittedRuleSpec> =
        rules.iter().map(|rule| (&rule.id, rule)).collect();
    let mut resolved_all = Vec::with_capacity(rules.len());

    for consumer in rules {
        let consumer_id = consumer.id.to_string();
        let mut consumer_observations = Vec::with_capacity(consumer.observations.len());

        for binding in &consumer.observations {
            let mut producers = Vec::new();
            match &binding.producers {
                ProducerSelection::Named(names) => {
                    for producer_id in names {
                        let Some(producer) = by_id.get(producer_id).copied() else {
                            return Err(AdmitError::ObservationBindings {
                                reason: HostText::from(format!(
                                    "{consumer_id}: missing producer {producer_id}"
                                )),
                            });
                        };
                        if producer_is_compatible(consumer, producer)
                            != ProducerCompatibility::Compatible
                        {
                            return Err(AdmitError::ObservationBindings {
                                reason: HostText::from(format!(
                                    "{consumer_id}: {producer_id} requires a separately scoped observation"
                                )),
                            });
                        }
                        if let Some(&ordinal) = ordinals.by_id.get(producer_id) {
                            producers.push(ObservationProducer {
                                rule: ordinal,
                                output: binding.output.clone(),
                            });
                        }
                    }
                }
                ProducerSelection::All => {
                    for producer in rules {
                        if producer.id == consumer.id {
                            continue;
                        }
                        if producer_is_compatible(consumer, producer)
                            == ProducerCompatibility::Compatible
                            && let Some(&ordinal) = ordinals.by_id.get(&producer.id)
                        {
                            producers.push(ObservationProducer {
                                rule: ordinal,
                                output: binding.output.clone(),
                            });
                        }
                    }
                }
            }

            if producers.is_empty() {
                return Err(AdmitError::ObservationBindings {
                    reason: HostText::from(format!(
                        "{consumer_id}: no producer for {}",
                        String::from(binding.name.clone())
                    )),
                });
            }

            consumer_observations.push(ContextObservation {
                name: binding.name.clone(),
                columns: binding.columns.clone(),
                producers,
            });
        }

        resolved_all.push(consumer_observations);
    }

    Ok(resolved_all)
}

/// Converts a typed [`ParameterCell`] into a kernel [`PlanConstant`].
#[must_use = "use the converted PlanConstant inside a parameter table entry"]
fn parameter_cell_to_constant(cell: &ParameterCell) -> PlanConstant {
    match cell {
        ParameterCell::Flag(FlagState::Raised) => {
            PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(1_i64)))
        }
        ParameterCell::Flag(FlagState::Lowered) => {
            PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(0_i64)))
        }
        ParameterCell::Number(number) => {
            PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(number.0)))
        }
        ParameterCell::Text(text) => PlanConstant::Text(LiteralText::from(text.0.clone())),
    }
}

/// Converts a typed [`ParameterValue`] into a kernel [`PlanConstant`].
#[must_use = "use the converted PlanConstant when binding rule parameters"]
pub fn parameter_value_to_constant(value: &ParameterValue) -> PlanConstant {
    match value {
        ParameterValue::Flag(FlagState::Raised) => {
            PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(1_i64)))
        }
        ParameterValue::Flag(FlagState::Lowered) => {
            PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(0_i64)))
        }
        ParameterValue::Number(number) => {
            PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(number.0)))
        }
        ParameterValue::Text(text) => PlanConstant::Text(LiteralText::from(text.0.clone())),
        ParameterValue::Numbers(numbers) => PlanConstant::List(
            numbers
                .0
                .iter()
                .map(|number| PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(number.0))))
                .collect(),
        ),
        ParameterValue::Texts(texts) => PlanConstant::List(
            texts
                .iter()
                .map(|text| PlanConstant::Text(LiteralText::from(text.0.clone())))
                .collect(),
        ),
        ParameterValue::TextSets(sets) => PlanConstant::List(
            sets.iter()
                .map(|set| {
                    PlanConstant::List(
                        set.iter()
                            .map(|text| PlanConstant::Text(LiteralText::from(text.0.clone())))
                            .collect(),
                    )
                })
                .collect(),
        ),
        ParameterValue::Tables(tables) => PlanConstant::List(
            tables
                .iter()
                .map(|table| {
                    PlanConstant::Map(
                        table
                            .entries
                            .iter()
                            .map(|(col, cell)| ConstantEntry {
                                key: ConstantEntryKey::from(col.as_ref().to_owned()),
                                value: parameter_cell_to_constant(cell),
                            })
                            .collect(),
                    )
                })
                .collect(),
        ),
    }
}

/// Classifies a load-time [`RuleRefusal`] into its direct error or refusal-port consultation path.
#[must_use = "handle the classified refusal disposition to build the right query error"]
pub fn classify_rule_refusal(refusal: &RuleRefusal) -> RefusalDisposition {
    if let RuleRefusal::Plan(plan_err) = refusal {
        if let PlanError::UnknownKind(unknown) = plan_err {
            return RefusalDisposition::UnknownKind {
                reason: DiagnosticText::from(PlanError::UnknownKind(unknown.clone()).to_string()),
            };
        }
        if let PlanError::Refused(check_error) = plan_err {
            let text = check_error.to_string();
            return if text.contains(MISSING_PARAMETER_SUBSTR) {
                RefusalDisposition::MissingParameter
            } else {
                RefusalDisposition::ConsultRefusalPort {
                    fallback: DiagnosticText::from(text),
                }
            };
        }
    }
    RefusalDisposition::ConsultRefusalPort {
        fallback: DiagnosticText::from(refusal.to_string()),
    }
}

/// Partition pending slots by their host relation schema.
pub(crate) struct AdmissionGroups<I> {
    /// Measurement adapter bound by the use case.
    instruments: I,
}

impl<I> AdmissionGroups<I>
where
    I: Instruments,
{
    /// Bind this owner to the caller's measurement adapter.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Partition pending slots by their host relation schema.
    pub(crate) fn partition_compatible_groups(
        &self,
        slot_hosted: &[SlotHosted],
    ) -> Vec<CompatibleGroup> {
        self.instruments.measure(AdmitPoint::Partition.into(), || {
            partition_compatible_groups(slot_hosted)
        })
    }
}
