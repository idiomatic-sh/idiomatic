//! Schedule candidate predicates before the first file visit.
use super::interface::FlowCompileServicePort;
use crate::pack_compile::constants as words;
use crate::pack_compile::schema::{
    AnchorProgram, CandidateFlow, CatalogRead, CommentGrammar, Guard, ScheduleError,
};
use instrumentation::Instruments;
use regex::bytes::Regex;
use regex_syntax::{
    ParserBuilder,
    hir::{Hir, HirKind},
};
use ryo_language::SyntaxProperty;
use ryo_plan::pattern_plan::types::{
    Comparison, EmissionPolicy, MatchClause, MatchProperty, MatchValue, Series,
};

/// Output rule ordinal.
type RuleIndex = usize;
/// Required on every successful path.
type Required = bool;
/// A pack-defined expression.
type Pattern = str;
/// Compile the demand of each emission arm.
pub(super) struct FlowCompileService<I> {
    /// Facts the grammar can answer while it owns the parse.
    contextual: &'static [SyntaxProperty],
    /// Caller measurements.
    instruments: I,
}
impl<I: Instruments> FlowCompileService<I> {
    /// Bind one grammar and recorder.
    pub(super) const fn new(contextual: &'static [SyntaxProperty], instruments: I) -> Self {
        Self {
            contextual,
            instruments,
        }
    }
}
impl<I: Instruments> FlowCompileServicePort for FlowCompileService<I> {
    fn compile_flow(
        &self,
        program: &mut AnchorProgram,
        rule: RuleIndex,
        plan: &MatchClause,
    ) -> Result<(), ScheduleError> {
        let _span = self.instruments.span(module_path!().into());
        let mut conditions = Vec::new();
        for condition in &plan.conditions {
            let pattern = if matches!(
                condition.comparison,
                Comparison::Matches | Comparison::Excludes
            ) {
                let MatchValue::Bytes(pattern_text) = &condition.right else {
                    return Err(ScheduleError::InvalidExpression);
                };
                Some(
                    Regex::new(pattern_text.as_ref())
                        .map_err(|_error| ScheduleError::InvalidExpression)?,
                )
            } else {
                None
            };
            let mut reads = Vec::new();
            demands(&condition.left, &mut reads);
            demands(&condition.right, &mut reads);
            conditions.push(Guard {
                reads,
                condition: condition.clone(),
                pattern,
            });
        }
        let expands = |guard: &Guard| {
            guard.reads.iter().any(|read| {
                matches!(
                    read.property,
                    SyntaxProperty::FlowPath
                        | SyntaxProperty::BindingTarget
                        | SyntaxProperty::DecorationItem
                        | SyntaxProperty::PatternCharacter
                        | SyntaxProperty::PatternReference
                        | SyntaxProperty::PatternIssue
                        | SyntaxProperty::PatternSequence
                        | SyntaxProperty::BindingDeclaration
                        | SyntaxProperty::PatternClass
                )
            })
        };
        let collection = conditions.iter().any(expands);
        let aggregate = conditions.iter().any(|guard| {
            matches!(
                guard.condition.left,
                MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..)
            )
        });
        conditions.sort_by_key(|guard| !expands(guard));
        let (early, conditions): (Vec<_>, Vec<_>) = conditions.into_iter().partition(|guard| {
            early(&guard.condition.left, collection) && early(&guard.condition.right, collection)
        });
        let mut contextual = Vec::new();
        for read in conditions.iter().flat_map(|guard| &guard.reads) {
            if (requires_context(read.property) || self.contextual.contains(&read.property))
                && !contextual.contains(read)
            {
                if !self.contextual.contains(&read.property) {
                    return Err(ScheduleError::UnsupportedProperty(read.property));
                }
                contextual.push(*read);
            }
        }
        let comment = if let EmissionPolicy::Comments {
            rule: name,
            directive,
            entry,
        } = &plan.suppression
        {
            install_comments(program, directive.as_ref(), entry.as_ref())?;
            Some(name.as_ref().into())
        } else {
            None
        };
        program.flows.push(CandidateFlow {
            contextual,
            comment,
            early,
            collection,
            aggregate,
            rule,
            extent: plan.extent,
            conditions,
            suppression: match &plan.suppression {
                EmissionPolicy::Unconditional | EmissionPolicy::Comments { .. } => None,
                EmissionPolicy::Suppress(request) => Some(request.clone()),
            },
        });
        Ok(())
    }
}

/// Expansion changes capture text and coordinates, but preserves the file name.
fn early(value: &MatchValue, collection: Required) -> Required {
    match value {
        MatchValue::Read(_, MatchProperty::File) | MatchValue::Bytes(_) | MatchValue::Number(_) => {
            true
        }
        MatchValue::Read(_, MatchProperty::Fact(_))
        | MatchValue::Path(_)
        | MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::SameSet(..) => false,
        MatchValue::Read(..) | MatchValue::Between(..) => !collection,
        MatchValue::StripPrefix(input, _) | MatchValue::StripSuffix(input, _) => {
            early(input, collection)
        }
        MatchValue::BitLength(left, right)
        | MatchValue::Add(left, right)
        | MatchValue::Subtract(left, right) => early(left, collection) && early(right, collection),
    }
}

/// Keep the division between spelling and parse-dependent facts exhaustive.
fn requires_context(property: SyntaxProperty) -> Required {
    match property {
        SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::FlowPath
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::PatternClass => true,
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericWidth
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericFractionLength
        | SyntaxProperty::NumericIntegerLength
        | SyntaxProperty::NumericFractionGroup
        | SyntaxProperty::NumericIntegerGroup
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StaticName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem => false,
    }
}

/// A concatenation must visit every part. A choice may take any one branch.
fn guarantees(hir: &Hir, names: &[&Pattern]) -> Required {
    match hir.kind() {
        HirKind::Capture(group) => {
            group
                .name
                .as_deref()
                .is_some_and(|name| names.contains(&name))
                || guarantees(&group.sub, names)
        }
        HirKind::Repetition(repeat) => repeat.min > 0 && guarantees(&repeat.sub, names),
        HirKind::Concat(parts) => parts.iter().any(|part| guarantees(part, names)),
        HirKind::Alternation(parts) => parts.iter().all(|part| guarantees(part, names)),
        HirKind::Empty | HirKind::Literal(_) | HirKind::Class(_) | HirKind::Look(_) => false,
    }
}

/// Check the same byte mode used to execute the expression.
fn required_capture(pattern: &Pattern, names: &[&Pattern]) -> Result<Regex, ScheduleError> {
    let hir = ParserBuilder::new()
        .utf8(false)
        .build()
        .parse(pattern)
        .map_err(|_error| ScheduleError::InvalidExpression)?;
    if !guarantees(&hir, names) {
        return Err(ScheduleError::InvalidExpression);
    }
    Regex::new(pattern).map_err(|_error| ScheduleError::InvalidExpression)
}

/// All rules in the pack share one parsed directive grammar.
fn install_comments(
    program: &mut AnchorProgram,
    directive: &Pattern,
    entry: &Pattern,
) -> Result<(), ScheduleError> {
    if let Some(grammar) = &program.comments {
        if grammar.directive.as_str() != directive || grammar.entry.as_str() != entry {
            return Err(ScheduleError::ConflictingTests);
        }
    } else {
        program.comments = Some(CommentGrammar {
            directive: required_capture(
                directive,
                &[words::SAME, words::NEXT, words::DISABLE, words::ENABLE],
            )?,
            entry: required_capture(entry, &[words::NAME])?,
        });
    }
    Ok(())
}

/// Schedule provider reads at the first comparison that needs them.
fn demands(value: &MatchValue, reads: &mut Vec<CatalogRead>) {
    match value {
        MatchValue::Read(slot, MatchProperty::Fact(property)) => {
            let read = CatalogRead {
                slot: *slot,
                property: *property,
            };
            if !reads.contains(&read) {
                reads.push(read);
            }
        }
        MatchValue::BitLength(left, right)
        | MatchValue::Add(left, right)
        | MatchValue::Subtract(left, right) => {
            demands(left, reads);
            demands(right, reads);
        }
        MatchValue::StripSuffix(value, _) | MatchValue::StripPrefix(value, _) => {
            demands(value, reads);
        }
        MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
            column_demands(series, reads);
        }
        MatchValue::SameSet(..)
        | MatchValue::Between(..)
        | MatchValue::Read(..)
        | MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::Number(_) => {}
    }
}

/// Aggregate and scalar reads share the immutable owner of an expanded item.
fn column_demands(input: &Series, reads: &mut Vec<CatalogRead>) {
    match input {
        Series::Column(slot, field) => {
            demands(&MatchValue::Read(*slot, MatchProperty::Fact(*field)), reads);
        }
        Series::Difference(left, right) | Series::PriorMax(left, right) => {
            column_demands(left, reads);
            column_demands(right, reads);
        }
        Series::Start(_) => {}
    }
}
