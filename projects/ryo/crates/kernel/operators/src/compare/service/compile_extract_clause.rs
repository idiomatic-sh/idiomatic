//! Single-clause Stage-1 extract column compilation, demand propagation, and capability validation.

use super::super::errors::CompareCompileError;
use super::super::schema::CompiledExtractColumn;
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, FullRegexData};
use crate::direct_match::concepts::vm_ir::search::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::FactRead;
use ryo_language::walk::concepts::syntax_tree_provider::interface::ProviderCapabilities;
use ryo_language::{Flag, KindBits, SyntaxProperty};
use ryo_plan::compare_plan::types::{ExtractClause, ExtractExpr};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchClause, MatchCondition, MatchElement, MatchPlan, MatchProperty,
    MatchValue, Series, StructuralMatch,
};
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::PropertySupport;
use ryo_table::table::types::Count;
use std::collections::{BTreeMap, BTreeSet};

/// High-water capacity cap for reusable extract metadata worklist stacks.
const WORK_RETAIN_CAP: usize = 256_usize;

/// Return whether `property` is a multi-row collection property.
const fn is_collection_prop(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Return whether `property` requires CFG analysis from the syntax provider.
const fn is_flow_prop(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::FlowPath
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Collect the element category (`Node`, `Token`, etc.) bound to each capture slot in `shape`.
fn collect_slot_elements(shape: &StructuralMatch) -> BTreeMap<usize, MatchElement> {
    let mut out = BTreeMap::new();
    let mut stack = Vec::with_capacity(8_usize);
    stack.push(shape);
    while let Some(cur) = stack.pop() {
        match cur.capture {
            CaptureMode::Project => {
                out.extend([(0_usize, cur.element)]);
            }
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                out.extend([(usize::from(slot), cur.element)]);
            }
            CaptureMode::Local => {}
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
    out
}

/// Collect `(slot, property)` collection reads already expanded by `matcher.conditions`.
fn collect_expanded_collections(matcher: &MatchClause) -> BTreeSet<(Count, SyntaxProperty)> {
    let mut out = BTreeSet::new();
    let mut stack: Vec<&MatchValue> = Vec::with_capacity(matcher.conditions.len() * 2_usize);
    for cond in &matcher.conditions {
        stack.push(&cond.left);
        stack.push(&cond.right);
    }
    while let Some(val) = stack.pop() {
        match val {
            MatchValue::Read(slot, MatchProperty::Fact(prop))
                if is_collection_prop(*prop) == Flag::Raised =>
            {
                out.extend([(*slot, *prop)]);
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

/// Demands discovered inside extraction column expressions that must propagate to Stage-1 compilation.
struct ExtractColumnDemands<'a> {
    /// `(slot, kinds)` pairs required by `AncestorCount` in extraction columns (borrowed, zero clone).
    anc_counts: Vec<(Count, &'a [KindBits])>,
    /// Slots reading `MatchProperty::FieldIndex`.
    field_index_slots: BTreeSet<Count>,
    /// `(slot, prop)` flow-fact reads requiring control-flow evaluation.
    flow_reads: BTreeSet<(Count, SyntaxProperty)>,
}

impl ExtractColumnDemands<'_> {
    /// Propagate extraction column demands into `matcher.conditions` so Stage-1 compilation activates them.
    fn apply_to(&self, matcher: &mut MatchClause) {
        let mut seen_anc_queries: BTreeSet<(Count, &[KindBits])> = BTreeSet::new();
        let mut kind_bufs: Vec<Vec<KindBits>> = vec![Vec::new(); self.anc_counts.len()];
        for &(slot, kinds) in &self.anc_counts {
            if seen_anc_queries.insert((slot, kinds))
                && let Some(mut buf) = kind_bufs.pop()
            {
                buf.extend_from_slice(kinds);
                matcher.conditions.push(MatchCondition {
                    left: MatchValue::AncestorCount(slot, buf),
                    comparison: Comparison::AtLeast,
                    right: MatchValue::Number(Integer::from(0_i64)),
                });
            }
        }
        for &slot in &self.field_index_slots {
            matcher.conditions.push(MatchCondition {
                left: MatchValue::Read(slot, MatchProperty::FieldIndex),
                comparison: Comparison::AtLeast,
                right: MatchValue::Number(Integer::from(0_i64)),
            });
        }
        for &(slot, prop) in &self.flow_reads {
            matcher.conditions.push(MatchCondition {
                left: MatchValue::Read(slot, MatchProperty::Fact(prop)),
                comparison: Comparison::AtLeast,
                right: MatchValue::Number(Integer::from(i64::MIN)),
            });
        }
    }
}

/// Unified single-worklist item covering extract value traversal and regex-target eligibility checks.
enum ExtractMetaItem<'a> {
    /// Inspect an extract `MatchValue` subtree for slots, facts, demands, and inline regexes.
    Value(&'a MatchValue),
    /// Unwrap transparent modifiers and verify that a regex target is lexical or an eligible leaf fact.
    CheckRegexTarget(&'a MatchValue),
}

/// Compile one Stage-1 inline extract regex pattern at pack compile time.
fn compile_extract_byte_regex(pattern: &str) -> Result<CompiledRegex, CompareCompileError> {
    let compiled = CompiledByteRegex::new(pattern)
        .ok()
        .ok_or(CompareCompileError::InvalidRegex)?;
    Ok(CompiledRegex::Full(Box::new(FullRegexData {
        regex: compiled,
        min_len: 0_usize,
        has_first_byte: Flag::Lowered,
        first_byte: [0_u64; 2],
    })))
}

/// Reusable per-column output buffers threaded into `ExtractClauseCompiler::analyze_scalar`.
struct ColumnScratch {
    /// Compiled inline regexes for the current column.
    regexes: Vec<CompiledRegex>,
    /// Deduplicated fact reads for the current column.
    reads: BTreeSet<FactRead>,
}

/// Stateful Stage-1 extract clause compiler reusing a single unified worklist across all columns.
struct ExtractClauseCompiler<'a> {
    /// Collection properties already expanded by the clause's matcher conditions.
    expanded_collections: BTreeSet<(Count, SyntaxProperty)>,
    /// Capture slot index -> structural `MatchElement` category map (O(log S) lookup).
    slot_elements: BTreeMap<usize, MatchElement>,
    /// Syntax provider capabilities validated against every required fact read.
    capabilities: ProviderCapabilities,
    /// Accumulated Stage-1 demands across all columns in the clause.
    demands: ExtractColumnDemands<'a>,
    /// Capture slots referenced by any column that must stay exported by the VM.
    exported_slots: BTreeSet<Count>,
    /// Reusable unified traversal worklist.
    work: Vec<ExtractMetaItem<'a>>,
}

impl<'a> ExtractClauseCompiler<'a> {
    /// Unwrap one transparent modifier or validate that `target` is an eligible regex leaf.
    fn check_regex_target(&mut self, target: &'a MatchValue) -> Result<(), CompareCompileError> {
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
                    self.slot_elements.get(&usize::from(*slot)),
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
            | MatchValue::DistinctCount(_) => Err(CompareCompileError::InvalidRegex),
        }
    }

    /// Analyze one scalar column expression in a single unified worklist pass.
    fn analyze_scalar(
        &mut self,
        val: &'a MatchValue,
        scratch: &mut ColumnScratch,
    ) -> Result<(), CompareCompileError> {
        self.work.clear();
        if self.work.capacity() > WORK_RETAIN_CAP {
            self.work.shrink_to(WORK_RETAIN_CAP);
        }
        self.work.push(ExtractMetaItem::Value(val));
        while let Some(item) = self.work.pop() {
            match item {
                ExtractMetaItem::CheckRegexTarget(target) => self.check_regex_target(target)?,
                ExtractMetaItem::Value(cur) => match cur {
                    MatchValue::Read(slot, MatchProperty::Fact(property)) => {
                        self.exported_slots.extend([*slot]);
                        if is_collection_prop(*property) == Flag::Raised
                            && !self.expanded_collections.contains(&(*slot, *property))
                        {
                            return Err(CompareCompileError::UnsupportedExtractExpr);
                        }
                        if is_flow_prop(*property) == Flag::Raised {
                            self.demands.flow_reads.extend([(*slot, *property)]);
                        }
                        scratch.reads.extend([FactRead {
                            slot: *slot,
                            property: *property,
                        }]);
                    }
                    MatchValue::Read(slot, MatchProperty::FieldIndex) => {
                        self.exported_slots.extend([*slot]);
                        self.demands.field_index_slots.extend([*slot]);
                    }
                    MatchValue::Read(slot, _)
                    | MatchValue::LeadingGap(slot)
                    | MatchValue::TrailingGap(slot)
                    | MatchValue::ChildCount(slot, _) => {
                        self.exported_slots.extend([*slot]);
                    }
                    MatchValue::Between(lhs, rhs) => {
                        self.exported_slots.extend([*lhs, *rhs]);
                    }
                    MatchValue::AncestorCount(slot, kinds) => {
                        self.exported_slots.extend([*slot]);
                        self.demands.anc_counts.push((*slot, kinds.as_slice()));
                    }
                    MatchValue::CountMatches(inner, pattern)
                    | MatchValue::DistinctMatches(inner, pattern) => {
                        scratch
                            .regexes
                            .push(compile_extract_byte_regex(pattern.as_ref())?);
                        self.work.push(ExtractMetaItem::Value(inner));
                        self.work.push(ExtractMetaItem::CheckRegexTarget(inner));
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
                        return Err(CompareCompileError::UnsupportedExtractExpr);
                    }
                    MatchValue::StripPrefix(inner, _)
                    | MatchValue::StripSuffix(inner, _)
                    | MatchValue::Lower(inner)
                    | MatchValue::NaturalKey(inner)
                    | MatchValue::CharLen(inner) => {
                        self.work.push(ExtractMetaItem::Value(inner));
                    }
                    MatchValue::Concat(lhs, rhs)
                    | MatchValue::Add(lhs, rhs)
                    | MatchValue::Subtract(lhs, rhs) => {
                        self.work.push(ExtractMetaItem::Value(rhs));
                        self.work.push(ExtractMetaItem::Value(lhs));
                    }
                    MatchValue::Bytes(_) | MatchValue::Number(_) => {}
                },
            }
        }
        Ok(())
    }

    /// Verify that every fact read required by an extract column is supported by `self.capabilities`.
    fn validate_reads(&self, reads: &BTreeSet<FactRead>) -> Result<(), CompareCompileError> {
        for read in reads {
            if self
                .capabilities
                .supported_properties
                .support(read.property)
                == PropertySupport::Unsupported
            {
                return Err(CompareCompileError::DirectCompile(
                    DirectCompileError::UnsupportedProperty(read.property),
                ));
            }
            if self.slot_elements.get(&usize::from(read.slot)) == Some(&MatchElement::Token)
                && self.capabilities.token_properties.support(read.property)
                    == PropertySupport::Unsupported
            {
                return Err(CompareCompileError::DirectCompile(
                    DirectCompileError::UnsupportedProperty(read.property),
                ));
            }
        }
        Ok(())
    }
}

/// Compiled Stage-1 clause columns, augmented `MatchPlan`, and exported VM slot list.
pub(super) struct CompiledExtractClause {
    /// Compiled column projections aligned with the target relation schema.
    pub(super) columns: Box<[CompiledExtractColumn]>,
    /// Stage-1 `MatchPlan` augmented with all extraction column demands.
    pub(super) match_plan: MatchPlan,
    /// Capture slots read by extraction columns that must remain exported by the VM.
    pub(super) exported: Box<[Count]>,
}

/// Compile one `ExtractClause` into its compiled columns, augmented `MatchPlan`, and exported slots.
pub(super) fn compile_extract_clause(
    clause: &ExtractClause,
    capabilities: ProviderCapabilities,
) -> Result<CompiledExtractClause, CompareCompileError> {
    let owned_clause = clause.clone();
    let mut compiler = ExtractClauseCompiler {
        expanded_collections: collect_expanded_collections(&clause.matcher),
        slot_elements: collect_slot_elements(&clause.matcher.root),
        capabilities,
        demands: ExtractColumnDemands {
            anc_counts: Vec::new(),
            field_index_slots: BTreeSet::new(),
            flow_reads: BTreeSet::new(),
        },
        exported_slots: BTreeSet::new(),
        work: Vec::with_capacity(8_usize),
    };
    let mut scratch = ColumnScratch {
        regexes: Vec::with_capacity(2_usize),
        reads: BTreeSet::new(),
    };
    let mut cols = Vec::with_capacity(clause.columns.len());
    for (col_ref, owned_col) in clause.columns.iter().zip(owned_clause.columns) {
        scratch.regexes.clear();
        scratch.reads.clear();
        match &col_ref.expr {
            ExtractExpr::SlotSpan(slot) => compiler.exported_slots.extend([*slot]),
            ExtractExpr::HullSpan(start_slot, end_slot) => {
                compiler.exported_slots.extend([*start_slot, *end_slot]);
            }
            ExtractExpr::Scalar(val) => {
                compiler.analyze_scalar(val, &mut scratch)?;
            }
        }
        compiler.validate_reads(&scratch.reads)?;
        let regexes: Box<[CompiledRegex]> = scratch.regexes.drain(..).collect();
        let reads: Box<[FactRead]> = scratch.reads.iter().copied().collect();
        cols.push(CompiledExtractColumn {
            cell_type: owned_col.cell_type,
            expr: owned_col.expr,
            regexes,
            reads,
        });
    }
    let mut augmented = owned_clause.matcher;
    compiler.demands.apply_to(&mut augmented);
    Ok(CompiledExtractClause {
        columns: cols.into_boxed_slice(),
        match_plan: MatchPlan {
            first: augmented,
            alternatives: Vec::new(),
        },
        exported: compiler.exported_slots.into_iter().collect(),
    })
}
