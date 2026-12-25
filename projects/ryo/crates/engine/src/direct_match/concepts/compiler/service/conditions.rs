//! Condition, disjunctive `or` group, and regex-target compilation.

use super::screening::compile_compiled_regex;
use super::{has_win, is_col, is_file_only, is_flow, visit_val};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledCondition, CompiledOrGroup, ConditionRegex, FactRead};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchElement, MatchProperty, MatchValue, OrBranches,
    Series, StructuralMatch,
};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::ops::ControlFlow;

pub(super) fn compile_or_groups(
    root: &StructuralMatch,
    groups: &[OrBranches],
    needs_cfg: &mut Flag,
) -> Result<(Vec<CompiledOrGroup>, Vec<CompiledOrGroup>), DirectCompileError> {
    let (mut fg, mut rg) = (Vec::new(), Vec::new());
    for g in groups {
        let mut brs = Vec::with_capacity(g.0.len());
        for b in &g.0 {
            let mut cb = Vec::with_capacity(b.len());
            for c in b {
                validate_cond_regex(root, c)?;
                if has_win(&c.left) || has_win(&c.right) || matches!(c.right, MatchValue::Path(_)) {
                    return Err(DirectCompileError::InvalidRegex);
                }
                let cc = compile_cond(c)?;
                if cc.reads.iter().any(|r| {
                    r.property == SyntaxProperty::FlowPath
                        || is_col(r.property)
                        || matches!(
                            r.property,
                            SyntaxProperty::DecorationTarget | SyntaxProperty::DecorationArguments
                        )
                }) {
                    return Err(DirectCompileError::InvalidRegex);
                }
                if cc.reads.iter().any(|r| is_flow(r.property)) {
                    *needs_cfg = Flag::Raised;
                }
                cb.push(cc);
            }
            brs.push(cb.into_boxed_slice());
        }
        let fo = brs
            .iter()
            .all(|b| b.iter().all(|c| is_file_only(&c.condition)));
        if fo {
            fg.push(CompiledOrGroup(brs.into_boxed_slice()));
        } else {
            rg.push(CompiledOrGroup(brs.into_boxed_slice()));
        }
    }
    Ok((fg, rg))
}

pub(super) fn compile_cond(c: &MatchCondition) -> Result<CompiledCondition, DirectCompileError> {
    let regex = if matches!(c.comparison, Comparison::Matches | Comparison::Excludes) {
        let MatchValue::Bytes(p) = &c.right else {
            return Err(DirectCompileError::InvalidRegex);
        };
        ConditionRegex::Pattern(Box::new(compile_compiled_regex(p.as_ref())?))
    } else {
        ConditionRegex::None
    };
    let mut reads = BTreeSet::new();
    fn ser(s: &Series, out: &mut BTreeSet<FactRead>) {
        match s {
            Series::Column(slot, property) => drop(out.insert(FactRead {
                slot: *slot,
                property: *property,
            })),
            Series::Difference(a, b) | Series::PriorMax(a, b) => {
                ser(a, out);
                ser(b, out);
            }
            Series::Start(_) => {}
        }
    }
    let mut rec = |x: &MatchValue| match x {
        MatchValue::Read(slot, MatchProperty::Fact(property)) => drop(reads.insert(FactRead {
            slot: *slot,
            property: *property,
        })),
        MatchValue::Maximum(s) | MatchValue::DistinctCount(s) => ser(s, &mut reads),
        _ => {}
    };
    visit_val(&c.left, &mut rec);
    visit_val(&c.right, &mut rec);
    Ok(CompiledCondition {
        condition: c.clone(),
        regex,
        reads: reads.into_iter().collect(),
    })
}

pub(super) fn validate_cond_regex(
    root: &StructuralMatch,
    c: &MatchCondition,
) -> Result<(), DirectCompileError> {
    if !matches!(c.comparison, Comparison::Matches | Comparison::Excludes) {
        return Ok(());
    }
    fn el(s: &StructuralMatch, sl: Count) -> ControlFlow<MatchElement> {
        if s.capture
            == if sl == Count(0) {
                CaptureMode::Project
            } else {
                CaptureMode::Operand(sl)
            }
        {
            return ControlFlow::Break(s.element);
        }
        s.edges.iter().try_for_each(|e| el(&e.target, sl))
    }
    let ok = matches!(
        &c.left,
        MatchValue::Between(..)
            | MatchValue::Read(
                _,
                MatchProperty::File
                    | MatchProperty::Fact(
                        SyntaxProperty::StringDecoded
                            | SyntaxProperty::StaticName
                            | SyntaxProperty::QualifiedName
                            | SyntaxProperty::BindingTarget
                            | SyntaxProperty::PatternFlags
                            | SyntaxProperty::PatternCharacter
                            | SyntaxProperty::DecorationItem
                            | SyntaxProperty::DecorationTarget
                            | SyntaxProperty::NumericDigits
                            | SyntaxProperty::NumericSuffix
                    )
            )
    ) || matches!(&c.left, MatchValue::Read(s, MatchProperty::Text) if el(root, *s) == ControlFlow::Break(MatchElement::Token));
    if ok {
        Ok(())
    } else {
        Err(DirectCompileError::InvalidRegex)
    }
}

pub(super) fn cond_stage(c: &CompiledCondition, cols: &BTreeSet<Count>) -> Count {
    if has_win(&c.condition.left) || has_win(&c.condition.right) {
        return Count(6);
    }
    if c.reads.iter().any(|r| is_flow(r.property)) {
        return Count(5);
    }
    if c.reads.iter().any(|r| is_col(r.property)) {
        return Count(3);
    }
    let mut hit = false;
    let mut chk = |x: &MatchValue| {
        hit |= match x {
            MatchValue::Read(s, _) => cols.contains(s),
            MatchValue::Between(a, b) => cols.contains(a) || cols.contains(b),
            _ => false,
        }
    };
    if !cols.is_empty() {
        visit_val(&c.condition.left, &mut chk);
        visit_val(&c.condition.right, &mut chk);
    }
    if hit {
        Count(4)
    } else if c.reads.is_empty() {
        Count(0)
    } else {
        Count(2)
    }
}
