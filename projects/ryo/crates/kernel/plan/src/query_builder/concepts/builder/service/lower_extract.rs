//! Stage-1 extract column lowering, slot-element indexing, expanded-collection tracking, and regex/capability verification.

use super::super::super::super::errors::QueryBuildError;
use super::super::super::super::schema::{ExtractCellExpr, ExtractClauseSpec};
use super::super::super::super::types::CaptureName;
use super::super::super::super::types::FactExpr;
use super::super::types::{
    BuilderSlotPropKey, BuilderTextSlice, BuilderValidationCache, DirectiveVerdict,
    ExtractRegexCheck, ExtractVerifyCtx, ExtractVerifyWork, FactDomain, LoweredExtractCell,
    SlotTable,
};
use crate::compare_plan::types::{CompareCellType, ExtractExpr};
use crate::pattern_plan::types::{
    CaptureMode, MatchClause, MatchElement, MatchProperty, MatchValue, StructuralMatch,
};
use regex_syntax::ParserBuilder as RegexParserBuilder;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_relations::description::types::{PropertySupport, SyntaxProperty, WordText};
use ryo_relations::table::types::Count;

/// Collect `slot -> MatchElement` across `root` in one iterative O(S) pass.
pub(super) fn collect_slot_elements(root: &StructuralMatch) -> FxHashMap<Count, MatchElement> {
    let mut out = FxHashMap::with_hasher(FxBuildHasher);
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        match cur.capture {
            CaptureMode::Project => {
                out.extend([(Count::ZERO, cur.element)]);
            }
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                out.extend([(slot, cur.element)]);
            }
            CaptureMode::Local => {}
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
    out
}

/// Classify whether `property` is a multi-row collection-valued `SyntaxProperty`.
const fn is_collection_property(property: SyntaxProperty) -> DirectiveVerdict {
    match property {
        SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::BindingDeclaration => DirectiveVerdict::Valid,
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericExact
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::FlowPath => DirectiveVerdict::Invalid,
    }
}

/// Collect multi-row collection properties already expanded by `matcher.conditions`.
pub(super) fn collect_expanded_collections(matcher: &MatchClause) -> FxHashSet<BuilderSlotPropKey> {
    let mut out = FxHashSet::with_hasher(FxBuildHasher);
    let mut stack: Vec<&MatchValue> = Vec::with_capacity(matcher.conditions.len() * 2_usize);
    for cond in &matcher.conditions {
        stack.push(&cond.left);
        stack.push(&cond.right);
    }
    while let Some(val) = stack.pop() {
        match val {
            MatchValue::Read(slot, MatchProperty::Fact(prop))
                if is_collection_property(*prop) == DirectiveVerdict::Valid =>
            {
                out.extend([BuilderSlotPropKey {
                    slot: *slot,
                    property: *prop,
                }]);
            }
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::Tuple(items) => stack.extend(items.iter().rev()),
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
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Read(..)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Path(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    out
}

/// Collect all borrowed logical capture slices referenced by one `FactExpr`.
fn collect_expr_captures(expr: &FactExpr) -> Vec<BuilderTextSlice<'_>> {
    let mut out = Vec::with_capacity(4_usize);
    let mut stack = vec![expr];
    while let Some(cur) = stack.pop() {
        match cur {
            FactExpr::Read(cap, _)
            | FactExpr::LeadingGap(cap)
            | FactExpr::TrailingGap(cap)
            | FactExpr::AncestorCount(cap, _)
            | FactExpr::ChildCount(cap, _) => out.push(BuilderTextSlice(cap.as_ref())),
            FactExpr::Between(lhs_cap, rhs_cap) => {
                out.push(BuilderTextSlice(lhs_cap.as_ref()));
                out.push(BuilderTextSlice(rhs_cap.as_ref()));
            }
            FactExpr::Tuple(items) => stack.extend(items.iter().rev()),
            FactExpr::Concat(lhs, rhs) | FactExpr::Add(lhs, rhs) | FactExpr::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            FactExpr::StripPrefix(inner, _)
            | FactExpr::StripSuffix(inner, _)
            | FactExpr::Lower(inner)
            | FactExpr::NaturalKey(inner)
            | FactExpr::CharLen(inner)
            | FactExpr::CountMatches(inner, _)
            | FactExpr::DistinctMatches(inner, _)
            | FactExpr::FirstInFile(inner)
            | FactExpr::PrevInFile(inner)
            | FactExpr::PriorCountInFile(inner)
            | FactExpr::CountInFile(inner) => stack.push(inner),
            FactExpr::Path(_)
            | FactExpr::Text(_)
            | FactExpr::TextSet(_)
            | FactExpr::TupleSet(_)
            | FactExpr::Number(_)
            | FactExpr::Maximum(_)
            | FactExpr::DistinctCount(_) => {}
        }
    }
    out
}

/// Collect all borrowed capture slices referenced by an extract column list.
pub(super) fn collect_extract_column_slots(spec: &ExtractClauseSpec) -> Vec<BuilderTextSlice<'_>> {
    spec.columns
        .iter()
        .flat_map(|col| match &col.expr {
            ExtractCellExpr::Scalar(expr) => collect_expr_captures(expr),
            ExtractCellExpr::SlotSpan(cap) => vec![BuilderTextSlice(cap.as_ref())],
            ExtractCellExpr::HullSpan(lhs_cap, rhs_cap) => {
                vec![
                    BuilderTextSlice(lhs_cap.as_ref()),
                    BuilderTextSlice(rhs_cap.as_ref()),
                ]
            }
            ExtractCellExpr::EmittedSpan | ExtractCellExpr::WitnessIdentity => Vec::new(),
        })
        .collect()
}

/// Verify one Stage-1 extract regex target matches the compiler's lexical-only / bounded-fact contract.
fn check_extract_regex_target<'a>(
    target: &'a MatchValue,
    slot_elements: &FxHashMap<Count, MatchElement>,
) -> Result<ExtractRegexCheck<'a>, QueryBuildError> {
    match target {
        MatchValue::Lower(inner)
        | MatchValue::NaturalKey(inner)
        | MatchValue::FirstInFile(inner)
        | MatchValue::PrevInFile(inner) => Ok(ExtractRegexCheck::Unwrap(inner)),
        MatchValue::Between(_, _)
        | MatchValue::LeadingGap(_)
        | MatchValue::TrailingGap(_)
        | MatchValue::Read(
            _,
            MatchProperty::File
            | MatchProperty::FileModule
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
                | SyntaxProperty::NumericSuffix,
            ),
        ) => Ok(ExtractRegexCheck::Valid),
        MatchValue::Read(slot, MatchProperty::Text)
            if matches!(
                slot_elements.get(slot),
                Some(MatchElement::Token | MatchElement::Line | MatchElement::File)
            ) =>
        {
            Ok(ExtractRegexCheck::Valid)
        }
        MatchValue::Read(..)
        | MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::Tuple(_)
        | MatchValue::TupleSet(_)
        | MatchValue::Number(_)
        | MatchValue::StripPrefix(..)
        | MatchValue::StripSuffix(..)
        | MatchValue::Concat(..)
        | MatchValue::CharLen(_)
        | MatchValue::Add(..)
        | MatchValue::Subtract(..)
        | MatchValue::AncestorCount(..)
        | MatchValue::ChildCount(..)
        | MatchValue::CountMatches(..)
        | MatchValue::DistinctMatches(..)
        | MatchValue::PriorCountInFile(_)
        | MatchValue::CountInFile(_)
        | MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_) => Err(QueryBuildError::InvalidPattern),
    }
}

/// Verify one Stage-1 extract byte regex parses cleanly at query build time.
fn check_extract_byte_regex(pattern: BuilderTextSlice<'_>) -> Result<(), QueryBuildError> {
    match RegexParserBuilder::new()
        .utf8(false)
        .build()
        .parse(pattern.0)
    {
        Ok(hir) => {
            drop(hir);
            Ok(())
        }
        Err(err) => {
            drop(err);
            Err(QueryBuildError::InvalidPattern)
        }
    }
}

impl BuilderValidationCache<'_> {
    /// Admit one Stage-1 extract byte regex once per compile pass, caching only valid patterns.
    fn admit_extract_byte_regex(&mut self, pattern: &WordText) -> Result<(), QueryBuildError> {
        if self.verified_extract_regexes.contains(pattern) {
            return Ok(());
        }
        check_extract_byte_regex(BuilderTextSlice(pattern.as_ref()))?;
        self.verified_extract_regexes.extend([pattern.clone()]);
        Ok(())
    }

    /// Verify that a Stage-1 extract scalar expression is supported, regex-valid, and capability-admitted.
    fn verify_extract_scalar(
        &mut self,
        val: &MatchValue,
        ctx: &ExtractVerifyCtx<'_>,
    ) -> Result<(), QueryBuildError> {
        let mut stack = vec![ExtractVerifyWork::Value(val)];
        let mut pending_regexes: Vec<&WordText> = Vec::with_capacity(4_usize);
        while let Some(item) = stack.pop() {
            match item {
                ExtractVerifyWork::RegexTarget(target) => {
                    match check_extract_regex_target(target, ctx.slot_elements)? {
                        ExtractRegexCheck::Valid => {}
                        ExtractRegexCheck::Unwrap(inner) => {
                            stack.push(ExtractVerifyWork::RegexTarget(inner));
                        }
                    }
                }
                ExtractVerifyWork::Value(cur) => match cur {
                    MatchValue::Read(slot, MatchProperty::Fact(prop)) => {
                        if ctx.capabilities.supported_properties[*prop]
                            == PropertySupport::Unsupported
                        {
                            return Err(QueryBuildError::UnsupportedProperty(*prop));
                        }
                        if ctx.slot_elements.get(slot) == Some(&MatchElement::Token)
                            && ctx.capabilities.token_properties[*prop]
                                == PropertySupport::Unsupported
                        {
                            return Err(QueryBuildError::UnsupportedProperty(*prop));
                        }
                        if is_collection_property(*prop) == DirectiveVerdict::Valid
                            && !ctx.expanded_collections.contains(&BuilderSlotPropKey {
                                slot: *slot,
                                property: *prop,
                            })
                        {
                            return Err(QueryBuildError::InvalidExpression);
                        }
                    }
                    MatchValue::CountMatches(inner, pattern)
                    | MatchValue::DistinctMatches(inner, pattern) => {
                        if !self.verified_extract_regexes.contains(pattern) {
                            pending_regexes.push(pattern);
                        }
                        stack.push(ExtractVerifyWork::Value(inner));
                        stack.push(ExtractVerifyWork::RegexTarget(inner));
                    }
                    MatchValue::Path(_)
                    | MatchValue::ByteSet(_)
                    | MatchValue::Tuple(_)
                    | MatchValue::TupleSet(_)
                    | MatchValue::Maximum(_)
                    | MatchValue::DistinctCount(_)
                    | MatchValue::FirstInFile(_)
                    | MatchValue::PrevInFile(_)
                    | MatchValue::PriorCountInFile(_)
                    | MatchValue::CountInFile(_) => return Err(QueryBuildError::InvalidExpression),
                    MatchValue::Concat(lhs, rhs)
                    | MatchValue::Add(lhs, rhs)
                    | MatchValue::Subtract(lhs, rhs) => {
                        stack.push(ExtractVerifyWork::Value(rhs));
                        stack.push(ExtractVerifyWork::Value(lhs));
                    }
                    MatchValue::StripPrefix(inner, _)
                    | MatchValue::StripSuffix(inner, _)
                    | MatchValue::Lower(inner)
                    | MatchValue::NaturalKey(inner)
                    | MatchValue::CharLen(inner) => stack.push(ExtractVerifyWork::Value(inner)),
                    MatchValue::Bytes(_)
                    | MatchValue::Number(_)
                    | MatchValue::Read(..)
                    | MatchValue::Between(..)
                    | MatchValue::LeadingGap(_)
                    | MatchValue::TrailingGap(_)
                    | MatchValue::AncestorCount(..)
                    | MatchValue::ChildCount(..) => {}
                },
            }
        }
        pending_regexes
            .into_iter()
            .try_for_each(|pattern| self.admit_extract_byte_regex(pattern))
    }
}

impl<'a> SlotTable<'a> {
    /// Lower one Stage-1 extract column expression into `LoweredExtractCell`.
    pub(super) fn lower_extract_column(
        &mut self,
        expr: &'a ExtractCellExpr,
        ctx: &ExtractVerifyCtx<'_>,
        cache: &mut BuilderValidationCache<'_>,
    ) -> Result<LoweredExtractCell, QueryBuildError> {
        match expr {
            ExtractCellExpr::SlotSpan(cap) => {
                let Some(&slot) = self.index_by_name.get(&BuilderTextSlice(cap.as_ref())) else {
                    return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                        cap.as_ref(),
                    )));
                };
                Ok(LoweredExtractCell {
                    cell_type: CompareCellType::Span,
                    expr: ExtractExpr::SlotSpan(slot),
                })
            }
            ExtractCellExpr::HullSpan(lhs_cap, rhs_cap) => {
                let Some(&lhs_slot) = self.index_by_name.get(&BuilderTextSlice(lhs_cap.as_ref()))
                else {
                    return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                        lhs_cap.as_ref(),
                    )));
                };
                let Some(&rhs_slot) = self.index_by_name.get(&BuilderTextSlice(rhs_cap.as_ref()))
                else {
                    return Err(QueryBuildError::UnboundCapture(CaptureName::from(
                        rhs_cap.as_ref(),
                    )));
                };
                Ok(LoweredExtractCell {
                    cell_type: CompareCellType::Span,
                    expr: ExtractExpr::HullSpan(lhs_slot, rhs_slot),
                })
            }
            ExtractCellExpr::EmittedSpan => Ok(LoweredExtractCell {
                cell_type: CompareCellType::Span,
                expr: ExtractExpr::EmittedSpan,
            }),
            ExtractCellExpr::WitnessIdentity => Ok(LoweredExtractCell {
                cell_type: CompareCellType::Witness,
                expr: ExtractExpr::WitnessIdentity,
            }),
            ExtractCellExpr::Scalar(scalar) => {
                let lowered = self.lower_fact_expr(scalar)?;
                if self.names.len() != ctx.initial_slots.0 {
                    return Err(QueryBuildError::InvalidExpression);
                }
                cache.verify_extract_scalar(&lowered.value, ctx)?;
                let cell_type = match lowered.domain {
                    FactDomain::Number => CompareCellType::Number,
                    FactDomain::Text => {
                        if matches!(lowered.value, MatchValue::Read(_, MatchProperty::File)) {
                            CompareCellType::File
                        } else {
                            CompareCellType::Text
                        }
                    }
                    FactDomain::Expression
                    | FactDomain::Tuple { .. }
                    | FactDomain::TextSet
                    | FactDomain::TupleSet(_) => {
                        return Err(QueryBuildError::InvalidExpression);
                    }
                };
                Ok(LoweredExtractCell {
                    cell_type,
                    expr: ExtractExpr::Scalar(lowered.value),
                })
            }
        }
    }
}
