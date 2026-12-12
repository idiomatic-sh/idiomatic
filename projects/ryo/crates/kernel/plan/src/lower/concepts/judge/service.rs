//! Standalone checked-query pack preparation and conversion traits for plan identifiers.

use crate::lower::concepts::intern::service::placeholder_value;
use crate::lower::concepts::judge::types::JudgePack;
use crate::lower::constants::{
    COUNT_ROWS_IN, COUNT_ROWS_OUT, OUTCOME_ACCEPTED, OUTCOME_REFUSED, POINT_EXPANSION, POINT_JUDGE,
    POINT_KIND_CHECK, POINT_LOGICAL, POINT_LOWER, POINT_LOWER_PACK, POINT_PARTITION,
    POINT_PASS_AXES, POINT_PASS_COUNTS, POINT_PASS_SEMIJOINS, POINT_PASS_USES, POINT_TYPING,
    PlanCount, PlanOutcome, PlanPoint, SYNTHETIC_QUERY,
};
use crate::lower::errors::RuleIdSchemaError;
use crate::lower::types::{
    DeclaredShape, PackPrograms, PackRule, RuleContext, RuleId, RuleIdText, RuleRole, WrittenText,
};
use instrumentation::Instruments;
use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};
use ryo_operators::RuleOrdinal;
use ryo_ryoql::{CheckedQuery, RuleProgram, SharedProgram};
use ryo_table::Shape;
use std::collections::BTreeMap;
use std::fmt;

/// Assemble the declarations, parameters and program of a standalone query.
#[derive(Debug)]
pub(crate) struct QueryPacks<I> {
    /// Shared with the lowering service.
    instruments: I,
}

impl<I: Instruments> QueryPacks<I> {
    /// Bind the measuring adapter once at planner construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Build the synthetic single-rule pack and declared shapes used when lowering a standalone checked query.
    pub(crate) fn build_judge_pack(&self, query: &CheckedQuery) -> JudgePack {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::build_judge_pack)).into(),
            || {
                let rule_id = RuleId::from(RuleIdText::from(SYNTHETIC_QUERY.to_owned()));
                let mut params = BTreeMap::new();
                for param in &query.parameters {
                    drop(params.insert(param.name.clone(), placeholder_value(param.kind)));
                }
                let mut parameters = BTreeMap::new();
                drop(parameters.insert(rule_id.clone(), params));
                let pack = PackPrograms {
                    rules: vec![PackRule {
                        ordinal: RuleOrdinal::from(0_u32),
                        role: RuleRole::Emits,
                        rule: rule_id,
                        source: query.source.clone(),
                        program: RuleProgram::Parsed(SharedProgram::from(query.root.clone())),
                        context: RuleContext {
                            parameters,
                            tables: Vec::new(),
                            observations: Vec::new(),
                        },
                    }],
                    fragments: query.modules.clone(),
                };
                let declared: Vec<DeclaredShape> = query
                    .named
                    .iter()
                    .map(|named| DeclaredShape {
                        name: named.name.clone(),
                        shape: Shape::from(named.columns.clone()),
                    })
                    .collect();
                JudgePack { pack, declared }
            },
        )
    }
}

impl From<PlanPoint> for PointName {
    fn from(point: PlanPoint) -> Self {
        match point {
            PlanPoint::Lower => const { point_literal(POINT_LOWER) },
            PlanPoint::LowerPack => const { point_literal(POINT_LOWER_PACK) },
            PlanPoint::Expansion => const { point_literal(POINT_EXPANSION) },
            PlanPoint::Typing => const { point_literal(POINT_TYPING) },
            PlanPoint::PassUses => const { point_literal(POINT_PASS_USES) },
            PlanPoint::PassSemijoins => const { point_literal(POINT_PASS_SEMIJOINS) },
            PlanPoint::PassCounts => const { point_literal(POINT_PASS_COUNTS) },
            PlanPoint::PassAxes => const { point_literal(POINT_PASS_AXES) },
            PlanPoint::Partition => const { point_literal(POINT_PARTITION) },
            PlanPoint::KindCheck => const { point_literal(POINT_KIND_CHECK) },
            PlanPoint::Logical => const { point_literal(POINT_LOGICAL) },
            PlanPoint::Judge => const { point_literal(POINT_JUDGE) },
        }
    }
}

impl From<PlanCount> for CountName {
    fn from(count: PlanCount) -> Self {
        match count {
            PlanCount::RowsIn => const { count_literal(COUNT_ROWS_IN) },
            PlanCount::RowsOut => const { count_literal(COUNT_ROWS_OUT) },
        }
    }
}

impl From<PlanOutcome> for OutcomeName {
    fn from(outcome: PlanOutcome) -> Self {
        match outcome {
            PlanOutcome::Accepted => const { outcome_literal(OUTCOME_ACCEPTED) },
            PlanOutcome::Refused => const { outcome_literal(OUTCOME_REFUSED) },
        }
    }
}

// ignore: idiomatic.arch/validation-at-edges - canonical public kernel checked-value constructor pinned in SDK API
impl TryFrom<WrittenText> for RuleId {
    type Error = RuleIdSchemaError;

    fn try_from(value: WrittenText) -> Result<Self, Self::Error> {
        let text = String::from(value);
        if text.trim().is_empty() {
            Err(RuleIdSchemaError::Blank)
        } else {
            Ok(Self::from(RuleIdText::from(text)))
        }
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_ref().as_ref())
    }
}

impl fmt::Display for WrittenText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_ref())
    }
}
