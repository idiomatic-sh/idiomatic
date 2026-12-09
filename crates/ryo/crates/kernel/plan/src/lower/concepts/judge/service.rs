//! Standalone checked-query judgment service and conversion traits for plan identifiers.

use crate::expansion::interface::{Expand as _, ExpandRequest};
use crate::expansion::service::{ExpansionService, calls};
use crate::kind_check::interface::KindCheck as _;
use crate::kind_check::service::KindCheckService;
use crate::kind_check::types::KindVerdict;
use crate::lower::concepts::intern::service::{failure_to_plan_error, placeholder_value};
use crate::lower::concepts::judge::types::JudgeDeps;
use crate::lower::concepts::split::service::count_reachable_steps;
use crate::lower::constants::{
    POINT_EXPANSION, POINT_JUDGE, POINT_KIND_CHECK, POINT_LOGICAL, POINT_LOWER, POINT_LOWER_PACK,
    POINT_PARTITION, POINT_PASS_AXES, POINT_PASS_COUNTS, POINT_PASS_SEMIJOINS, POINT_PASS_USES,
    POINT_TYPING, PlanPoint, SYNTHETIC_QUERY,
};
use crate::lower::errors::{PlanError, RuleIdSchemaError};
use crate::lower::types::{
    DeclaredShape, JudgedQuery, PackPrograms, PackRule, RuleContext, RuleEmit, RuleId, RuleIdText,
    RuleRole, WrittenText,
};
use crate::passes::interface::Passes;
use crate::typing::interface::Typing as _;
use crate::typing::service::TypingService;
use instrumentation::{Instruments, PointName};
use ryo_operators::{Compare, OperatorCatalog, RuleOrdinal};
use ryo_relations::{Catalog, Description, KindVocabularies, Terms};
use ryo_ryoql::{CheckError, CheckedQuery, RuleProgram, SharedProgram};
use ryo_table::Shape;
use std::collections::BTreeMap;
use std::fmt;

/// Execute `judge` priority: typed checks -> lowering/admission/emit -> kind check.
pub(crate) fn judge_query<Cmp, Cat, Desc, Trm, Ops, Pas, Inst>(
    deps: &JudgeDeps<'_, Cmp, Cat, Desc, Trm, Ops, Pas, Inst>,
    query: &CheckedQuery,
    kinds: &KindVocabularies,
) -> Result<JudgedQuery, PlanError>
where
    Cmp: Compare + Send + Sync,
    Cat: Catalog + Send + Sync,
    Desc: Description + Send + Sync,
    Trm: Terms + Send + Sync,
    Ops: OperatorCatalog + Send + Sync,
    Pas: Passes,
    Inst: Instruments,
{
    let typing = TypingService::new(deps.instruments.clone());
    let typed = typing
        .check(query, deps.catalog, deps.description, deps.terms)
        .map_err(|fault| PlanError::Refused(CheckError::from(*fault)))?;

    if !query.observations.is_empty() {
        return Ok(JudgedQuery {
            steps: typed.steps,
            headings: typed.headings,
        });
    }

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
    let expansion = ExpansionService::new(deps.instruments.clone());
    let mut expanded = expansion.expand(ExpandRequest {
        pack: &pack,
        catalog: deps.catalog,
        operators: deps.operators,
        hosted: &query.hosted,
        declared: &declared,
        bound_observations: &query.observations,
    });
    if let Some(failed) = expanded.unplanned.first() {
        return Err(failure_to_plan_error(&failed.failure));
    }
    deps.passes.mark(&mut expanded.steps);
    let Some(RuleEmit::Written(written_emit)) = expanded.rules.first().map(|rule| &rule.emit)
    else {
        return Err(PlanError::MissingEmit);
    };
    if !kinds.0.is_empty() {
        let kind_checker = KindCheckService::new(deps.instruments.clone());
        if let KindVerdict::Unknown(unknown) = kind_checker.check(
            calls(&expanded.steps),
            &expanded.relations,
            kinds,
            deps.catalog,
            deps.compare,
        ) {
            return Err(PlanError::UnknownKind(unknown));
        }
    }
    let steps = count_reachable_steps(deps.operators, calls(&expanded.steps), written_emit.step);
    Ok(JudgedQuery {
        steps,
        headings: typed.headings,
    })
}

impl From<PlanPoint> for PointName {
    fn from(point: PlanPoint) -> Self {
        match point {
            PlanPoint::Lower => POINT_LOWER,
            PlanPoint::LowerPack => POINT_LOWER_PACK,
            PlanPoint::Expansion => POINT_EXPANSION,
            PlanPoint::Typing => POINT_TYPING,
            PlanPoint::PassUses => POINT_PASS_USES,
            PlanPoint::PassSemijoins => POINT_PASS_SEMIJOINS,
            PlanPoint::PassCounts => POINT_PASS_COUNTS,
            PlanPoint::PassAxes => POINT_PASS_AXES,
            PlanPoint::Partition => POINT_PARTITION,
            PlanPoint::KindCheck => POINT_KIND_CHECK,
            PlanPoint::Logical => POINT_LOGICAL,
            PlanPoint::Judge => POINT_JUDGE,
        }
    }
}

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
