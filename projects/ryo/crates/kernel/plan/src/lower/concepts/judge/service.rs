//! Standalone checked-query pack preparation and conversion traits for plan identifiers.

use super::interface::JudgeServicePort;
use crate::expansion::types::RuleRole;
use crate::lower::concepts::judge::types::JudgePack;
use crate::lower::constants::COUNT_ROWS_IN;
use crate::lower::constants::COUNT_ROWS_OUT;
use crate::lower::constants::OUTCOME_ACCEPTED;
use crate::lower::constants::OUTCOME_REFUSED;
use crate::lower::constants::PLACEHOLDER_TRUE;
use crate::lower::constants::POINT_EXPANSION;
use crate::lower::constants::POINT_JUDGE;
use crate::lower::constants::POINT_KIND_CHECK;
use crate::lower::constants::POINT_LOGICAL;
use crate::lower::constants::POINT_LOWER;
use crate::lower::constants::POINT_LOWER_PACK;
use crate::lower::constants::POINT_PARTITION;
use crate::lower::constants::POINT_PASS_AXES;
use crate::lower::constants::POINT_PASS_COUNTS;
use crate::lower::constants::POINT_PASS_SEMIJOINS;
use crate::lower::constants::POINT_PASS_USES;
use crate::lower::constants::POINT_TYPING;
use crate::lower::constants::PlanCount;
use crate::lower::constants::PlanOutcome;
use crate::lower::constants::PlanPoint;
use crate::lower::errors::WrittenText;
use crate::lower::schema::BuiltinRule;
use crate::lower::schema::RuleId;
use crate::lower::types::DeclaredShape;
use crate::lower::types::PackPrograms;
use crate::lower::types::PackRule;
use crate::lower::types::RuleContext;
use instrumentation::CountName;
use instrumentation::Instruments;
use instrumentation::OutcomeName;
use instrumentation::PointName;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_ryoql::check::types::CheckedQuery;
use ryo_ryoql::parse::types::RuleProgram;
use ryo_ryoql::parse::types::SharedProgram;
use ryo_ryoql::ryo_ql_syntax::types::ParameterType;
use ryo_table::table::schema::Shape;
use std::collections::BTreeMap;
use std::fmt::Display;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// Assemble the declarations, parameters and program of a standalone query.
#[derive(Debug)]
pub(super) struct JudgeService<I> {
    /// Shared with the lowering service.
    instruments: I,
}

impl<I: Instruments> JudgeService<I> {
    /// Bind the measuring adapter once at planner construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl From<PlanPoint> for PointName {
    fn from(point: PlanPoint) -> Self {
        match point {
            PlanPoint::Lower => const { instrumentation::point_literal(POINT_LOWER) },
            PlanPoint::LowerPack => const { instrumentation::point_literal(POINT_LOWER_PACK) },
            PlanPoint::Expansion => const { instrumentation::point_literal(POINT_EXPANSION) },
            PlanPoint::Typing => const { instrumentation::point_literal(POINT_TYPING) },
            PlanPoint::PassUses => const { instrumentation::point_literal(POINT_PASS_USES) },
            PlanPoint::PassSemijoins => {
                const { instrumentation::point_literal(POINT_PASS_SEMIJOINS) }
            }
            PlanPoint::PassCounts => const { instrumentation::point_literal(POINT_PASS_COUNTS) },
            PlanPoint::PassAxes => const { instrumentation::point_literal(POINT_PASS_AXES) },
            PlanPoint::Partition => const { instrumentation::point_literal(POINT_PARTITION) },
            PlanPoint::KindCheck => const { instrumentation::point_literal(POINT_KIND_CHECK) },
            PlanPoint::Logical => const { instrumentation::point_literal(POINT_LOGICAL) },
            PlanPoint::Judge => const { instrumentation::point_literal(POINT_JUDGE) },
        }
    }
}

impl From<PlanCount> for CountName {
    fn from(count: PlanCount) -> Self {
        match count {
            PlanCount::RowsIn => const { instrumentation::count_literal(COUNT_ROWS_IN) },
            PlanCount::RowsOut => const { instrumentation::count_literal(COUNT_ROWS_OUT) },
        }
    }
}

impl From<PlanOutcome> for OutcomeName {
    fn from(outcome: PlanOutcome) -> Self {
        match outcome {
            PlanOutcome::Accepted => const { instrumentation::outcome_literal(OUTCOME_ACCEPTED) },
            PlanOutcome::Refused => const { instrumentation::outcome_literal(OUTCOME_REFUSED) },
        }
    }
}

impl Display for WrittenText {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.as_ref())
    }
}

impl<I: Instruments> JudgeServicePort for JudgeService<I> {
    /// Build the synthetic single-rule pack and declared shapes used when lowering a standalone checked query.
    fn build_judge_pack(&self, query: &CheckedQuery) -> JudgePack {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::build_judge_pack)).into(),
            || {
                let rule_id = RuleId::from(BuiltinRule::Query);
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

/// Produce a placeholder constant of `kind` for `judge` lowering.
fn placeholder_value(kind: ParameterType) -> PlanConstant {
    match kind {
        ParameterType::Flag => PlanConstant::Text(LiteralText::from(PLACEHOLDER_TRUE.to_owned())),
        ParameterType::Number => PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(0_i64))),
        ParameterType::Text => PlanConstant::Text(LiteralText::from(String::new())),
        ParameterType::Numbers
        | ParameterType::Texts
        | ParameterType::TextSets
        | ParameterType::Tables => PlanConstant::List(Vec::new()),
    }
}
