//! Pure admission operations: host validation, compatible-group partitioning, observation
//! resolution, parameter conversion, source-language resolution, and refusal classification.
use super::constants::MISSING_PARAMETER_SUBSTR;
use super::errors::AdmitError;
use super::interface::AdmitServicePort;
use super::types::CompatibleGroups;
use super::types::ResolvedObservations;
use super::types::RuleObservations;
use super::types::ValidatedHostRelations;
use super::types::{
    AdmitPoint, AdmittedRuleSpec, ColumnSchemaEntry, CompatibleGroup, DiagnosticText, FlagState,
    HostCell, HostRelation, HostRowNumber, HostSchemaKey, HostText, ParameterCell, ParameterValue,
    ProducerCompatibility, ProducerSelection, QueryApplicability, RefusalDisposition,
    RelationSchemaEntry, ResolvedSourceLanguage, RuleOrdinalMap, SlotHosted, SourceLanguage,
};
use instrumentation::Instruments;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_operators::compare::types::{
    ConstantEntry, ConstantEntryKey, LiteralText, PlanConstant, PlanNumber, WholeNumber,
};
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_plan::lower::errors::PlanError;
use ryo_plan::lower::schema::RuleId;
use ryo_plan::lower::types::{ContextObservation, ObservationProducer};
use ryo_programs::load::errors::RuleRefusal;
use ryo_relations::description::types::{HostKind, HostedRelation, LanguageName};
use ryo_ryoql::ryo_ql_syntax::schema::QueryModuleCatalog;
use ryo_table::table::types::Count;
use ryo_table::table::types::TableOrdinal;
use std::collections::{BTreeMap, BTreeSet};

/// Computes the canonical [`HostSchemaKey`] for a validated set of host relation declarations.
#[must_use = "use the computed canonical host schema key to group compatible requests"]
fn host_schema_key(hosted: &[HostedRelation]) -> HostSchemaKey {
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

/// Tests whether `producer` can legally feed an observation consumed by `consumer`.
fn producer_is_compatible(
    consumer: &AdmittedRuleSpec,
    producer: &AdmittedRuleSpec,
) -> ProducerCompatibility {
    let globs_match = consumer.include_patterns == producer.include_patterns
        && consumer.exclude_patterns == producer.exclude_patterns;
    let producer_self_contained =
        producer.parameters.is_empty() && producer.observations.is_empty();
    let modules_match = <&QueryModuleCatalog>::from(&consumer.query)
        == <&QueryModuleCatalog>::from(&producer.query);
    let applicability_compatible = producer.applicability == QueryApplicability::Always
        || producer.applicability == consumer.applicability;
    if globs_match && producer_self_contained && modules_match && applicability_compatible {
        ProducerCompatibility::Compatible
    } else {
        ProducerCompatibility::Incompatible
    }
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

/// Pure request admission service bound to a caller-selected measurement adapter.
#[derive(Clone, Debug)]
pub(super) struct AdmitService<I> {
    /// Measurement adapter bound by the composing root.
    instruments: I,
}

impl<I> AdmitService<I>
where
    I: Instruments,
{
    /// Bind this service to the caller's measurement adapter.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> AdmitServicePort for AdmitService<I>
where
    I: Instruments,
{
    fn validate_host_relations(
        &self,
        relations: &[HostRelation],
    ) -> Result<ValidatedHostRelations, AdmitError> {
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

        Ok(ValidatedHostRelations(hosted))
    }

    fn partition_compatible_groups(&self, slot_hosted: &[SlotHosted]) -> CompatibleGroups {
        self.instruments.measure(AdmitPoint::Partition.into(), || {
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

            CompatibleGroups(groups)
        })
    }

    fn resolve_source_language(
        &self,
        requested: &SourceLanguage,
        languages: &[LanguageName],
    ) -> Result<ResolvedSourceLanguage, AdmitError> {
        match requested {
            SourceLanguage::Recognized => Ok(ResolvedSourceLanguage::Recognized),
            SourceLanguage::Named(name) => {
                for (idx, language) in languages.iter().enumerate() {
                    if language.as_ref() == name.as_ref() {
                        let raw = u32::try_from(idx).map_err(|_overflow| {
                            AdmitError::SourceLanguage { name: name.clone() }
                        })?;
                        return Ok(ResolvedSourceLanguage::Fixed(LanguageNumber::from(raw)));
                    }
                }
                Err(AdmitError::SourceLanguage { name: name.clone() })
            }
        }
    }

    fn assign_rule_ordinals(&self, rules: &[AdmittedRuleSpec]) -> RuleOrdinalMap {
        let mut ids = Vec::with_capacity(rules.len());
        let mut by_id = BTreeMap::new();
        for (idx, rule) in rules.iter().enumerate() {
            let ordinal = RuleOrdinal::from(TableOrdinal::from_index(idx).0);
            ids.push(rule.id.clone());
            let _prev = by_id.insert(rule.id.clone(), ordinal);
        }
        RuleOrdinalMap { ids, by_id }
    }

    fn resolve_observations(
        &self,
        rules: &[AdmittedRuleSpec],
        ordinals: &RuleOrdinalMap,
    ) -> Result<ResolvedObservations, AdmitError> {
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

            resolved_all.push(RuleObservations(consumer_observations));
        }

        Ok(ResolvedObservations(resolved_all))
    }

    fn parameter_value_to_constant(&self, value: &ParameterValue) -> PlanConstant {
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
                    .map(|number| {
                        PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(number.0)))
                    })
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

    fn classify_rule_refusal(&self, refusal: &RuleRefusal) -> RefusalDisposition {
        if let RuleRefusal::Plan(plan_err) = refusal {
            if let PlanError::UnknownKind(unknown) = plan_err {
                return RefusalDisposition::UnknownKind {
                    reason: DiagnosticText::from(
                        PlanError::UnknownKind(unknown.clone()).to_string(),
                    ),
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
}
