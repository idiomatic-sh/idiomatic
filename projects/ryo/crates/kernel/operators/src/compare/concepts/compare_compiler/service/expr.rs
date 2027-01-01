//! Stage-2 scalar expression, comparison, regex/glob, tuple-set, and hoist compilation passes.

use super::super::super::super::errors::PlanCompileError;
use super::super::super::ir::schema::{
    ArityCount, CompareTextSlice, CompiledCompareComparison, CompiledCompareExpr,
    CompiledCompareMatcher, CompiledCycleSpec, CompiledSubquery, CycleId, RelationId,
    RelationLookup, RelationName, ScalarInt, SubqueryId, TextAtom, TextKey,
};
use super::super::types::{
    ClauseHoist, CompileExprFrame, CycleCompileInput, ExprBuildStack, ReachableCompileInput,
    RelationCatalog, TupleEncodeBuf,
};
use super::{CompareCompilerService, tuple_key};
use crate::direct_match::concepts::vm_search::schema::CompiledTextRegex;
use instrumentation::Instruments;
use regex::Regex as TextRegex;
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_plan::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use ryo_plan::compare_plan::types::{CompareComparison, CompareExpr};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::WordText;
use std::sync::Arc;

/// Intern one relation name into `catalog` and return its dense `RelationId`.
pub(super) fn intern_relation(
    catalog: &mut RelationCatalog,
    name: RelationLookup<'_>,
) -> RelationId {
    if let Some(&id) = catalog.by_name.get(name.0) {
        return id;
    }
    let id = RelationId(catalog.names.len());
    let owned = RelationName(Box::from(name.0));
    catalog.names.push(owned.clone());
    catalog.by_name.extend([(owned, id)]);
    id
}

/// Register one compiled hoisted subquery on `hoist` and return its dense `SubqueryId`.
pub(super) fn register_subquery(hoist: &mut ClauseHoist<'_>, spec: CompiledSubquery) -> SubqueryId {
    let id = SubqueryId(hoist.subqueries.len());
    hoist.subqueries.push(spec);
    id
}

/// Compile and register one directed-graph cycle check on `hoist`.
pub(super) fn register_cycle(
    hoist: &mut ClauseHoist<'_>,
    input: CycleCompileInput<'_>,
) -> Result<CycleId, PlanCompileError> {
    if matches!(input.from_expr, CompareExpr::Tuple(_))
        || matches!(input.to_expr, CompareExpr::Tuple(_))
    {
        return Err(PlanCompileError::UnsupportedTupleConversion);
    }
    let rel_id = intern_relation(hoist.relations, input.edge_relation);
    let spec = CompiledCycleSpec::Cyclic {
        edge_relation: rel_id,
        src_column: input.src_column,
        dst_column: input.dst_column,
        from_expr: compile_expr(input.from_expr)?,
        to_expr: compile_expr(input.to_expr)?,
    };
    let id = CycleId(hoist.cycles.len());
    hoist.cycles.push(spec);
    Ok(id)
}

/// Compile and register one directed-graph reachability count check on `hoist`.
pub(super) fn register_reachable(
    hoist: &mut ClauseHoist<'_>,
    input: ReachableCompileInput<'_>,
) -> Result<CycleId, PlanCompileError> {
    if matches!(input.from_expr, CompareExpr::Tuple(_))
        || matches!(input.rhs, CompareExpr::Tuple(_))
    {
        return Err(PlanCompileError::UnsupportedTupleConversion);
    }
    let rel_id = intern_relation(hoist.relations, input.edge_relation);
    let spec = CompiledCycleSpec::ReachableCount {
        edge_relation: rel_id,
        src_column: input.src_column,
        dst_column: input.dst_column,
        from_expr: compile_expr(input.from_expr)?,
        comparison: input.comparison,
        rhs: compile_expr(input.rhs)?,
    };
    let id = CycleId(hoist.cycles.len());
    hoist.cycles.push(spec);
    Ok(id)
}

/// Compile one UTF-8 text regex pattern string into a `CompiledTextRegex`.
fn compile_text_regex(
    pattern: CompareTextSlice<'_>,
) -> Result<CompiledTextRegex, PlanCompileError> {
    match TextRegex::new(pattern.0) {
        Ok(compiled) => Ok(CompiledTextRegex(compiled)),
        Err(_) => Err(PlanCompileError::InvalidRegex),
    }
}

/// Compile one capture regex pattern string into a shared `CompiledTextRegex`.
fn compile_capture_regex(
    pattern: CompareTextSlice<'_>,
) -> Result<Arc<CompiledTextRegex>, PlanCompileError> {
    Ok(Arc::new(compile_text_regex(pattern)?))
}

impl ExprBuildStack {
    /// Apply one post-order constructor frame to the compiled expression stack.
    fn reduce_frame(&mut self, frame: CompileExprFrame<'_>) -> Result<(), PlanCompileError> {
        let out = &mut self.0;
        match frame {
            CompileExprFrame::Compile(_) => return Err(PlanCompileError::InvalidRegex),
            CompileExprFrame::MakeTuple(count) => {
                let base = out
                    .len()
                    .checked_sub(count.0)
                    .ok_or(PlanCompileError::InvalidRegex)?;
                let items = out.split_off(base);
                out.push(CompiledCompareExpr::Tuple(items));
            }
            CompileExprFrame::MakeConcat => {
                let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) else {
                    return Err(PlanCompileError::InvalidRegex);
                };
                out.push(CompiledCompareExpr::Concat(Box::new(lhs), Box::new(rhs)));
            }
            CompileExprFrame::MakeCapture(regex) => {
                let Some(inner) = out.pop() else {
                    return Err(PlanCompileError::InvalidRegex);
                };
                out.push(CompiledCompareExpr::Capture(Box::new(inner), regex));
            }
            CompileExprFrame::MakeLower => {
                let Some(inner) = out.pop() else {
                    return Err(PlanCompileError::InvalidRegex);
                };
                out.push(CompiledCompareExpr::Lower(Box::new(inner)));
            }
            CompileExprFrame::MakeStripPrefix(affix) => {
                let Some(inner) = out.pop() else {
                    return Err(PlanCompileError::InvalidRegex);
                };
                out.push(CompiledCompareExpr::StripPrefix(
                    Box::new(inner),
                    TextAtom(Arc::from(affix.0)),
                ));
            }
            CompileExprFrame::MakeStripSuffix(affix) => {
                let Some(inner) = out.pop() else {
                    return Err(PlanCompileError::InvalidRegex);
                };
                out.push(CompiledCompareExpr::StripSuffix(
                    Box::new(inner),
                    TextAtom(Arc::from(affix.0)),
                ));
            }
            CompileExprFrame::MakeCharLen => {
                let Some(inner) = out.pop() else {
                    return Err(PlanCompileError::InvalidRegex);
                };
                out.push(CompiledCompareExpr::CharLen(Box::new(inner)));
            }
            CompileExprFrame::MakeNaturalKey => {
                let Some(inner) = out.pop() else {
                    return Err(PlanCompileError::InvalidRegex);
                };
                out.push(CompiledCompareExpr::NaturalKey(Box::new(inner)));
            }
            CompileExprFrame::MakeAdd => {
                let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) else {
                    return Err(PlanCompileError::InvalidRegex);
                };
                out.push(CompiledCompareExpr::Add(Box::new(lhs), Box::new(rhs)));
            }
            CompileExprFrame::MakeSubtract => {
                let (Some(rhs), Some(lhs)) = (out.pop(), out.pop()) else {
                    return Err(PlanCompileError::InvalidRegex);
                };
                out.push(CompiledCompareExpr::Subtract(Box::new(lhs), Box::new(rhs)));
            }
        }
        Ok(())
    }
}

/// Compile a planned `CompareExpr` iteratively into a `CompiledCompareExpr`.
pub(super) fn compile_expr(expr: &CompareExpr) -> Result<CompiledCompareExpr, PlanCompileError> {
    let mut work = vec![CompileExprFrame::Compile(expr)];
    let mut out = ExprBuildStack(Vec::with_capacity(4_usize));
    while let Some(frame) = work.pop() {
        let CompileExprFrame::Compile(cur) = frame else {
            out.reduce_frame(frame)?;
            continue;
        };
        match cur {
            CompareExpr::Column(col_ref) => out.0.push(CompiledCompareExpr::Column(*col_ref)),
            CompareExpr::Text(text) => {
                out.0.push(CompiledCompareExpr::Text(TextAtom(Arc::from(
                    text.as_ref(),
                ))));
            }
            CompareExpr::Number(num) => {
                out.0
                    .push(CompiledCompareExpr::Number(ScalarInt(i64::from(*num))));
            }
            CompareExpr::Tuple(items) => {
                work.push(CompileExprFrame::MakeTuple(ArityCount(items.len())));
                work.extend(items.iter().rev().map(CompileExprFrame::Compile));
            }
            CompareExpr::Concat(lhs, rhs) => {
                work.push(CompileExprFrame::MakeConcat);
                work.push(CompileExprFrame::Compile(rhs));
                work.push(CompileExprFrame::Compile(lhs));
            }
            CompareExpr::Capture(inner, pattern) => {
                let regex = compile_capture_regex(CompareTextSlice(pattern.as_ref()))?;
                work.push(CompileExprFrame::MakeCapture(regex));
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::Lower(inner) => {
                work.push(CompileExprFrame::MakeLower);
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::StripPrefix(inner, affix) => {
                work.push(CompileExprFrame::MakeStripPrefix(CompareTextSlice(
                    affix.as_ref(),
                )));
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::StripSuffix(inner, affix) => {
                work.push(CompileExprFrame::MakeStripSuffix(CompareTextSlice(
                    affix.as_ref(),
                )));
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::CharLen(inner) => {
                work.push(CompileExprFrame::MakeCharLen);
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::NaturalKey(inner) => {
                work.push(CompileExprFrame::MakeNaturalKey);
                work.push(CompileExprFrame::Compile(inner));
            }
            CompareExpr::Add(lhs, rhs) => {
                work.push(CompileExprFrame::MakeAdd);
                work.push(CompileExprFrame::Compile(rhs));
                work.push(CompileExprFrame::Compile(lhs));
            }
            CompareExpr::Subtract(lhs, rhs) => {
                work.push(CompileExprFrame::MakeSubtract);
                work.push(CompileExprFrame::Compile(rhs));
                work.push(CompileExprFrame::Compile(lhs));
            }
            CompareExpr::TextSet(_) | CompareExpr::NumberSet(_) | CompareExpr::TupleSet(_) => {
                return Err(PlanCompileError::InvalidRegex);
            }
        }
    }
    out.0.pop().ok_or(PlanCompileError::InvalidRegex)
}

/// Compile a `TextSet`, `NumberSet`, or `TupleSet` into a pre-indexed membership matcher.
fn compile_membership(rhs: &CompareExpr) -> Result<CompiledCompareMatcher, PlanCompileError> {
    match rhs {
        CompareExpr::TextSet(items) => {
            let mut set = FxHashSet::with_capacity_and_hasher(items.len(), FxBuildHasher);
            for item in items {
                set.extend([TextKey(Box::from(item.as_ref()))]);
            }
            Ok(CompiledCompareMatcher::TextSet(Box::new(set)))
        }
        CompareExpr::NumberSet(items) => {
            let mut set = FxHashSet::with_capacity_and_hasher(items.len(), FxBuildHasher);
            for item in items {
                set.extend([ScalarInt(i64::from(*item))]);
            }
            Ok(CompiledCompareMatcher::NumberSet(Box::new(set)))
        }
        CompareExpr::TupleSet(rows) => {
            let mut set = FxHashSet::with_capacity_and_hasher(rows.len(), FxBuildHasher);
            let mut buf = TupleEncodeBuf(Vec::with_capacity(64_usize));
            for row in rows {
                set.extend([tuple_key::encode_word_row(&mut buf, row.as_slice())]);
            }
            Ok(CompiledCompareMatcher::TupleSet(Box::new(set)))
        }
        CompareExpr::Column(_)
        | CompareExpr::Text(_)
        | CompareExpr::Number(_)
        | CompareExpr::Tuple(_)
        | CompareExpr::Concat(..)
        | CompareExpr::Capture(..)
        | CompareExpr::Lower(_)
        | CompareExpr::StripPrefix(..)
        | CompareExpr::StripSuffix(..)
        | CompareExpr::CharLen(_)
        | CompareExpr::NaturalKey(_)
        | CompareExpr::Add(..)
        | CompareExpr::Subtract(..) => Err(PlanCompileError::InvalidRegex),
    }
}

impl<L: CompareLowererServicePort, I: Instruments> CompareCompilerService<L, I> {
    /// Compile a non-empty glob slice into an anchored alternation regex matcher.
    fn compile_glob_set(
        &self,
        globs: &[WordText],
    ) -> Result<CompiledCompareMatcher, PlanCompileError> {
        let mut pattern_src = String::with_capacity(globs.len().saturating_mul(16_usize) + 8_usize);
        pattern_src.push('(');
        pattern_src.push('?');
        pattern_src.push(':');
        for (idx, glob) in globs.iter().enumerate() {
            if idx > 0_usize {
                pattern_src.push('|');
            }
            let part = self.compare_lower.glob_to_regex_source(glob);
            pattern_src.push_str(part.as_ref());
        }
        pattern_src.push(')');
        let regex = compile_text_regex(CompareTextSlice(pattern_src.as_str()))?;
        Ok(CompiledCompareMatcher::Regex(Box::new(regex)))
    }

    /// Precompile a scalar `CompareComparison` including regex, glob, and set matchers.
    pub(super) fn compile_comparison(
        &self,
        comp: &CompareComparison,
    ) -> Result<CompiledCompareComparison, PlanCompileError> {
        let left = compile_expr(&comp.left_expr)?;
        let matcher = match comp.operator {
            Comparison::Matches | Comparison::Excludes => {
                let CompareExpr::Text(pattern) = &comp.right_expr else {
                    return Err(PlanCompileError::InvalidRegex);
                };
                let regex = compile_text_regex(CompareTextSlice(pattern.as_ref()))?;
                CompiledCompareMatcher::Regex(Box::new(regex))
            }
            Comparison::Glob | Comparison::NotGlob => match &comp.right_expr {
                CompareExpr::Text(glob) => {
                    let pattern_src = self.compare_lower.glob_to_regex_source(glob);
                    let regex = compile_text_regex(CompareTextSlice(pattern_src.as_ref()))?;
                    CompiledCompareMatcher::Regex(Box::new(regex))
                }
                CompareExpr::TextSet(globs) if globs.is_empty() => {
                    CompiledCompareMatcher::NeverMatch
                }
                CompareExpr::TextSet(globs) => self.compile_glob_set(globs.as_slice())?,
                CompareExpr::Column(_)
                | CompareExpr::Number(_)
                | CompareExpr::NumberSet(_)
                | CompareExpr::Tuple(_)
                | CompareExpr::TupleSet(_)
                | CompareExpr::Concat(..)
                | CompareExpr::Capture(..)
                | CompareExpr::Lower(_)
                | CompareExpr::StripPrefix(..)
                | CompareExpr::StripSuffix(..)
                | CompareExpr::CharLen(_)
                | CompareExpr::NaturalKey(_)
                | CompareExpr::Add(..)
                | CompareExpr::Subtract(..) => return Err(PlanCompileError::InvalidRegex),
            },
            Comparison::In | Comparison::NotIn => compile_membership(&comp.right_expr)?,
            Comparison::Equal
            | Comparison::Unequal
            | Comparison::Less
            | Comparison::AtMost
            | Comparison::Greater
            | Comparison::AtLeast
            | Comparison::StartsWith
            | Comparison::NotStartsWith
            | Comparison::EndsWith
            | Comparison::NotEndsWith => {
                CompiledCompareMatcher::Scalar(compile_expr(&comp.right_expr)?)
            }
        };
        Ok(CompiledCompareComparison {
            left,
            comparison: comp.operator,
            matcher,
        })
    }
}
