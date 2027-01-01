//! Per-column Stage-1 extract expression analysis and provider-capability validation.

use super::super::super::super::errors::PlanCompileError;
use super::super::super::ir::schema::{BindingIndex, CompareTextSlice};
use super::super::constants::EXTRACT_WORK_RETAIN_CAP;
use super::super::types::{AncCountDemand, ExtractAnalyzeState, ExtractMetaItem, SlotPropertyKey};
use super::extract_regex;
use crate::direct_match::concepts::program_ir::schema::FactRead;
use crate::direct_match::errors::DirectCompileError;
use ryo_language::ProviderCapabilities;
use ryo_language::SyntaxProperty;
use ryo_plan::pattern_plan::types::{MatchElement, MatchProperty, MatchValue};
use ryo_relations::description::types::PropertySupport;
use ryo_relations::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};

impl<'a> ExtractAnalyzeState<'a> {
    /// Validate one regex target leaf or enqueue its unwrapped inner expression onto `self.work`.
    fn validate_regex_target(&mut self, target: &'a MatchValue) -> Result<(), PlanCompileError> {
        match target {
            MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner) => {
                self.work.push(ExtractMetaItem::CheckRegexTarget(inner));
                Ok(())
            }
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
            ) => Ok(()),
            MatchValue::Read(slot, MatchProperty::Text)
                if matches!(
                    self.slot_elements.get(&BindingIndex(usize::from(*slot))),
                    Some(MatchElement::Token | MatchElement::Line | MatchElement::File)
                ) =>
            {
                Ok(())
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
            | MatchValue::DistinctCount(_) => Err(PlanCompileError::InvalidRegex),
        }
    }

    /// Record one `MatchValue::Read(slot, MatchProperty::Fact(property))` demand into `self`.
    fn record_fact_read(
        &mut self,
        slot: Count,
        property: SyntaxProperty,
    ) -> Result<(), PlanCompileError> {
        let key = SlotPropertyKey { slot, property };
        self.exported_slots.extend([slot]);
        let is_coll = matches!(
            property,
            SyntaxProperty::PatternCharacter
                | SyntaxProperty::PatternClass
                | SyntaxProperty::PatternReference
                | SyntaxProperty::PatternSequence
                | SyntaxProperty::PatternIssue
                | SyntaxProperty::DecorationItem
                | SyntaxProperty::BindingTarget
                | SyntaxProperty::BindingDeclaration
        );
        let expanded: &BTreeSet<_> = &self.expanded_collections;
        if is_coll && !expanded.contains(&key) {
            return Err(PlanCompileError::UnsupportedExtractExpr);
        }
        if matches!(
            property,
            SyntaxProperty::FlowReachable
                | SyntaxProperty::FlowImplicitReturn
                | SyntaxProperty::FlowPath
        ) {
            self.demands.flow_reads.extend([key]);
        }
        self.reads.extend([FactRead { slot, property }]);
        Ok(())
    }
}

/// Analyze one scalar extraction column expression in a single unified worklist pass.
pub(super) fn analyze_scalar_column<'a>(
    val: &'a MatchValue,
    state: &mut ExtractAnalyzeState<'a>,
) -> Result<(), PlanCompileError> {
    state.work.clear();
    if state.work.capacity() > EXTRACT_WORK_RETAIN_CAP {
        state.work.shrink_to(EXTRACT_WORK_RETAIN_CAP);
    }
    state.work.push(ExtractMetaItem::Value(val));
    while let Some(item) = state.work.pop() {
        match item {
            ExtractMetaItem::CheckRegexTarget(target) => {
                state.validate_regex_target(target)?;
            }
            ExtractMetaItem::Value(cur) => match cur {
                MatchValue::Read(slot, MatchProperty::Fact(property)) => {
                    state.record_fact_read(*slot, *property)?;
                }
                MatchValue::Read(slot, MatchProperty::FieldIndex) => {
                    state.exported_slots.extend([*slot]);
                    state.demands.field_index_slots.extend([*slot]);
                }
                MatchValue::Read(slot, _)
                | MatchValue::LeadingGap(slot)
                | MatchValue::TrailingGap(slot)
                | MatchValue::ChildCount(slot, _) => {
                    state.exported_slots.extend([*slot]);
                }
                MatchValue::Between(lhs, rhs) => {
                    state.exported_slots.extend([*lhs, *rhs]);
                }
                MatchValue::AncestorCount(slot, kinds) => {
                    state.exported_slots.extend([*slot]);
                    state.demands.anc_counts.push(AncCountDemand {
                        slot: *slot,
                        kinds: kinds.as_slice(),
                    });
                }
                MatchValue::CountMatches(inner, pattern)
                | MatchValue::DistinctMatches(inner, pattern) => {
                    let regex =
                        extract_regex::compile_extract_regex(CompareTextSlice(pattern.as_ref()))?;
                    state.regexes.push(regex);
                    state.work.push(ExtractMetaItem::Value(inner));
                    state.work.push(ExtractMetaItem::CheckRegexTarget(inner));
                }
                MatchValue::Maximum(_)
                | MatchValue::DistinctCount(_)
                | MatchValue::FirstInFile(_)
                | MatchValue::PrevInFile(_)
                | MatchValue::PriorCountInFile(_)
                | MatchValue::CountInFile(_)
                | MatchValue::Path(_)
                | MatchValue::Tuple(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_) => {
                    return Err(PlanCompileError::UnsupportedExtractExpr);
                }
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner) => {
                    state.work.push(ExtractMetaItem::Value(inner));
                }
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    state.work.push(ExtractMetaItem::Value(rhs));
                    state.work.push(ExtractMetaItem::Value(lhs));
                }
                MatchValue::Bytes(_) | MatchValue::Number(_) => {}
            },
        }
    }
    Ok(())
}

/// Validate all fact reads collected for one extraction column against `capabilities`.
pub(super) fn validate_column_reads(
    reads: &BTreeSet<FactRead>,
    slot_elements: &BTreeMap<BindingIndex, MatchElement>,
    capabilities: ProviderCapabilities,
) -> Result<(), PlanCompileError> {
    for read in reads {
        if capabilities.supported_properties[read.property] == PropertySupport::Unsupported {
            return Err(PlanCompileError::DirectCompile(
                DirectCompileError::UnsupportedProperty(read.property),
            ));
        }
        if slot_elements.get(&BindingIndex(usize::from(read.slot))) == Some(&MatchElement::Token)
            && capabilities.token_properties[read.property] == PropertySupport::Unsupported
        {
            return Err(PlanCompileError::DirectCompile(
                DirectCompileError::UnsupportedProperty(read.property),
            ));
        }
    }
    Ok(())
}
