//! Single-clause Stage-1 `ExtractClause` lowering and matcher demand augmentation.

use super::super::super::super::errors::PlanCompileError;
use super::super::super::super::schema::CompiledExtractColumn;
use super::super::super::ir::schema::BindingIndex;
use super::super::types::{
    AncCountDemand, CompiledExtractClause, ExtractAnalyzeState, ExtractColumnDemands,
    SlotPropertyKey,
};
use super::extract_col;
use crate::direct_match::concepts::program_ir::schema::FactRead;
use crate::direct_match::concepts::vm_ir::schema::CompiledRegex;
use ryo_language::ProviderCapabilities;
use ryo_language::{KindBits, SyntaxProperty};
use ryo_plan::compare_plan::types::{ExtractClause, ExtractExpr};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchClause, MatchCondition, MatchElement, MatchPlan, MatchProperty,
    MatchValue, Series, StructuralMatch,
};
use ryo_relations::cells::types::Integer;
use std::collections::{BTreeMap, BTreeSet};

/// Collect structural element categories per capture slot from `shape`.
fn collect_slot_elements(shape: &StructuralMatch) -> BTreeMap<BindingIndex, MatchElement> {
    let mut out = BTreeMap::new();
    let mut stack = Vec::with_capacity(8_usize);
    stack.push(shape);
    while let Some(cur) = stack.pop() {
        match cur.capture {
            CaptureMode::Project => {
                out.extend([(BindingIndex(0_usize), cur.element)]);
            }
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                out.extend([(BindingIndex(usize::from(slot)), cur.element)]);
            }
            CaptureMode::Local => {}
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
    out
}

/// Collect multi-row collection properties already expanded by `matcher.conditions`.
fn collect_expanded_collections(matcher: &MatchClause) -> BTreeSet<SlotPropertyKey> {
    let mut out = BTreeSet::new();
    let mut stack: Vec<&MatchValue> = Vec::with_capacity(matcher.conditions.len() * 2_usize);
    for cond in &matcher.conditions {
        stack.push(&cond.left);
        stack.push(&cond.right);
    }
    while let Some(val) = stack.pop() {
        match val {
            MatchValue::Read(slot, MatchProperty::Fact(prop))
                if matches!(
                    prop,
                    SyntaxProperty::PatternCharacter
                        | SyntaxProperty::PatternClass
                        | SyntaxProperty::PatternReference
                        | SyntaxProperty::PatternSequence
                        | SyntaxProperty::PatternIssue
                        | SyntaxProperty::DecorationItem
                        | SyntaxProperty::BindingTarget
                        | SyntaxProperty::BindingDeclaration
                ) =>
            {
                out.extend([SlotPropertyKey {
                    slot: *slot,
                    property: *prop,
                }]);
            }
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs)
            | MatchValue::Concat(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner)
            | MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner)) => stack.push(inner),
            MatchValue::Read(..)
            | MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    out
}

/// Compile one Stage-1 `ExtractClause`, augmenting its matcher with extraction column demands.
pub(super) fn compile_extract_clause(
    clause: &ExtractClause,
    capabilities: ProviderCapabilities,
) -> Result<CompiledExtractClause, PlanCompileError> {
    let owned_clause = clause.clone();
    let mut state = ExtractAnalyzeState {
        expanded_collections: collect_expanded_collections(&clause.matcher),
        slot_elements: collect_slot_elements(&clause.matcher.root),
        demands: ExtractColumnDemands {
            anc_counts: Vec::new(),
            field_index_slots: BTreeSet::new(),
            flow_reads: BTreeSet::new(),
        },
        exported_slots: BTreeSet::new(),
        work: Vec::with_capacity(8_usize),
        regexes: Vec::with_capacity(2_usize),
        reads: BTreeSet::new(),
    };
    let mut cols = Vec::with_capacity(clause.columns.len());
    for (col_ref, owned_col) in clause.columns.iter().zip(owned_clause.columns) {
        state.regexes.clear();
        state.reads.clear();
        match &col_ref.expr {
            ExtractExpr::EmittedSpan | ExtractExpr::WitnessIdentity => {}
            ExtractExpr::SlotSpan(slot) => state.exported_slots.extend([*slot]),
            ExtractExpr::HullSpan(start_slot, end_slot) => {
                state.exported_slots.extend([*start_slot, *end_slot]);
            }
            ExtractExpr::Scalar(val) => {
                extract_col::analyze_scalar_column(val, &mut state)?;
            }
        }
        extract_col::validate_column_reads(&state.reads, &state.slot_elements, capabilities)?;
        let regexes: Box<[CompiledRegex]> = state.regexes.drain(..).collect();
        let reads: Box<[FactRead]> = state.reads.iter().copied().collect();
        cols.push(CompiledExtractColumn {
            cell_type: owned_col.cell_type,
            expr: owned_col.expr,
            regexes,
            reads,
        });
    }
    let mut augmented = owned_clause.matcher;
    let mut seen_anc_queries: BTreeSet<AncCountDemand<'_>> = BTreeSet::new();
    let mut kind_bufs: Vec<Vec<KindBits>> = vec![Vec::new(); state.demands.anc_counts.len()];
    for &demand in &state.demands.anc_counts {
        if seen_anc_queries.insert(demand)
            && let Some(mut buf) = kind_bufs.pop()
        {
            buf.extend_from_slice(demand.kinds);
            augmented.conditions.push(MatchCondition {
                left: MatchValue::AncestorCount(demand.slot, buf),
                comparison: Comparison::AtLeast,
                right: MatchValue::Number(Integer::from(0_i64)),
            });
        }
    }
    for &slot in &state.demands.field_index_slots {
        augmented.conditions.push(MatchCondition {
            left: MatchValue::Read(slot, MatchProperty::FieldIndex),
            comparison: Comparison::AtLeast,
            right: MatchValue::Number(Integer::from(0_i64)),
        });
    }
    for &key in &state.demands.flow_reads {
        augmented.conditions.push(MatchCondition {
            left: MatchValue::Read(key.slot, MatchProperty::Fact(key.property)),
            comparison: Comparison::AtLeast,
            right: MatchValue::Number(Integer::from(i64::MIN)),
        });
    }
    Ok(CompiledExtractClause {
        columns: cols.into_boxed_slice(),
        match_plan: MatchPlan {
            first: augmented,
            alternatives: Vec::new(),
        },
        exported: state.exported_slots.into_iter().collect(),
    })
}
