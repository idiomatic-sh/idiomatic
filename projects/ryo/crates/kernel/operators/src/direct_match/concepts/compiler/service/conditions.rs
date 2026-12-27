//! Condition, disjunctive `or` group, and regex-target compilation.

use super::super::constants::{
    GLOB_ALT_CLOSE, GLOB_ALT_SEP, GLOB_GROUP_OPEN, GLOB_QMARK, GLOB_STAR, GLOB_STAR_STAR,
    GLOB_STAR_STAR_SLASH,
};
use super::super::types::CompilerStr;
use super::super::types::local::{CompilerString, OrGroupSplit};
use super::{classify, regex_opt};
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, FullRegexData};
use crate::direct_match::concepts::vm_ir::search::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{CompiledTupleSet, ConditionRegex, FactRead};
use crate::direct_match::schema::{CompiledCondition, CompiledOrGroup};
use rustc_hash::FxHashSet;
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchElement, MatchProperty, MatchValue, OrBranches,
    Series, StructuralMatch,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::ops::ControlFlow;

/// Compiled disjunctive `or` groups along with derived CFG demand.
pub(super) struct CompiledOrGroups {
    /// Partition of compiled OR-groups into file-only and node-level groups.
    pub(super) split: OrGroupSplit,
    /// Whether any compiled OR-group condition requires CFG evaluation.
    pub(super) needs_cfg: Flag,
}

/// Output of compiling a single condition inside an OR-group branch.
struct CompiledOrCondOut {
    /// Compiled condition.
    compiled: CompiledCondition,
    /// Whether this condition requires CFG evaluation.
    needs_cfg: Flag,
    /// Whether this condition depends solely on file-level properties.
    file_only: Flag,
}

/// Validates and compiles a single condition inside a disjunctive `or` branch.
fn compile_or_cond(
    root: &StructuralMatch,
    cond: &MatchCondition,
) -> Result<CompiledOrCondOut, DirectCompileError> {
    validate_cond_regex(root, cond)?;
    if classify::has_group_win(&cond.left) == Flag::Raised
        || classify::has_group_win(&cond.right) == Flag::Raised
        || matches!(cond.right, MatchValue::Path(_))
    {
        return Err(DirectCompileError::InvalidRegex);
    }
    let compiled = compile_cond(cond)?;
    let mut needs_cfg = Flag::Lowered;
    for read in &compiled.reads {
        if read.property == SyntaxProperty::FlowPath
            || classify::is_col(read.property) == Flag::Raised
            || matches!(
                read.property,
                SyntaxProperty::DecorationTarget | SyntaxProperty::DecorationArguments
            )
        {
            return Err(DirectCompileError::InvalidRegex);
        }
        if classify::is_flow(read.property) == Flag::Raised {
            needs_cfg = Flag::Raised;
        }
    }
    let file_only = classify::is_file_only(&compiled.condition);
    Ok(CompiledOrCondOut {
        compiled,
        needs_cfg,
        file_only,
    })
}

/// Output of compiling one conjunctive branch of an OR-group.
struct CompiledOrBranchOut {
    /// Compiled branch conditions.
    conds: Box<[CompiledCondition]>,
    /// Whether any condition in the branch requires CFG evaluation.
    needs_cfg: Flag,
    /// Whether every condition in the branch is file-only.
    file_only: Flag,
}

/// Compiles a single conjunctive branch of a disjunctive `or` group.
fn compile_or_branch(
    root: &StructuralMatch,
    branch: &[MatchCondition],
) -> Result<CompiledOrBranchOut, DirectCompileError> {
    let mut compiled_branch = Vec::with_capacity(branch.len());
    let mut needs_cfg = Flag::Lowered;
    let mut file_only = Flag::Raised;
    for cond in branch {
        let out = compile_or_cond(root, cond)?;
        if out.needs_cfg == Flag::Raised {
            needs_cfg = Flag::Raised;
        }
        if out.file_only == Flag::Lowered {
            file_only = Flag::Lowered;
        }
        compiled_branch.push(out.compiled);
    }
    Ok(CompiledOrBranchOut {
        conds: compiled_branch.into_boxed_slice(),
        needs_cfg,
        file_only,
    })
}

/// Output of compiling one disjunctive `or` group.
struct CompiledOrGroupOut {
    /// Compiled OR-group.
    group: CompiledOrGroup,
    /// Whether any branch requires CFG evaluation.
    needs_cfg: Flag,
    /// Whether every branch in the group is file-only.
    file_only: Flag,
}

/// Compiles a single disjunctive `or` group.
fn compile_or_group(
    root: &StructuralMatch,
    group: &OrBranches,
) -> Result<CompiledOrGroupOut, DirectCompileError> {
    let mut branches = Vec::with_capacity(group.0.len());
    let mut needs_cfg = Flag::Lowered;
    let mut file_only = Flag::Raised;
    for branch in &group.0 {
        let out = compile_or_branch(root, branch)?;
        if out.needs_cfg == Flag::Raised {
            needs_cfg = Flag::Raised;
        }
        if out.file_only == Flag::Lowered {
            file_only = Flag::Lowered;
        }
        branches.push(out.conds);
    }
    Ok(CompiledOrGroupOut {
        group: CompiledOrGroup(branches.into_boxed_slice()),
        needs_cfg,
        file_only,
    })
}

/// Compiles disjunctive `or` groups and splits file-only groups from node-level groups.
pub(super) fn compile_or_groups(
    root: &StructuralMatch,
    groups: &[OrBranches],
) -> Result<CompiledOrGroups, DirectCompileError> {
    let (mut file_groups, mut row_groups) = (Vec::new(), Vec::new());
    let mut needs_cfg = Flag::Lowered;
    for group in groups {
        let out = compile_or_group(root, group)?;
        if out.needs_cfg == Flag::Raised {
            needs_cfg = Flag::Raised;
        }
        if out.file_only == Flag::Raised {
            file_groups.push(out.group);
        } else {
            row_groups.push(out.group);
        }
    }
    Ok(CompiledOrGroups {
        split: OrGroupSplit {
            file_or_groups: file_groups,
            or_groups: row_groups,
        },
        needs_cfg,
    })
}

/// Scanner state for single-pass glob-to-regex translation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GlobClassState {
    /// Outside any bracket character class.
    Normal,
    /// Immediately after an opening `[`, where `!` translates to `^`.
    ClassStart,
    /// Inside a bracket character class until the matching `]`.
    InClass,
}

/// Translates a path glob expression into an anchored regular expression string.
fn glob_pattern_to_regex(glob: CompilerStr<'_>) -> CompilerString {
    let raw = glob.0;
    let mut out = String::with_capacity(raw.len() * 2 + 2);
    out.push('^');
    let bytes = raw.as_bytes();
    let mut idx = 0;
    let mut in_brace = 0_usize;
    let mut class_state = GlobClassState::Normal;
    while let Some(&byte) = bytes.get(idx) {
        match class_state {
            GlobClassState::ClassStart if byte == b'!' => {
                out.push('^');
                idx += 1;
                class_state = GlobClassState::InClass;
            }
            GlobClassState::ClassStart | GlobClassState::InClass => {
                if byte == b']' {
                    out.push(']');
                    idx += 1;
                    class_state = GlobClassState::Normal;
                } else if let Some(ch) = raw.get(idx..).and_then(|tail| tail.chars().next()) {
                    out.push(ch);
                    idx += ch.len_utf8();
                    class_state = GlobClassState::InClass;
                } else {
                    break;
                }
            }
            GlobClassState::Normal => match byte {
                b'*' => {
                    if bytes.get(idx + 1) == Some(&b'*') {
                        if bytes.get(idx + 2) == Some(&b'/') {
                            out.push_str(GLOB_STAR_STAR_SLASH);
                            idx += 3;
                        } else {
                            out.push_str(GLOB_STAR_STAR);
                            idx += 2;
                        }
                    } else {
                        out.push_str(GLOB_STAR);
                        idx += 1;
                    }
                }
                b'?' => {
                    out.push_str(GLOB_QMARK);
                    idx += 1;
                }
                b'{' => {
                    in_brace += 1;
                    out.push_str(GLOB_GROUP_OPEN);
                    idx += 1;
                }
                b',' if in_brace > 0 => {
                    out.push('|');
                    idx += 1;
                }
                b'}' if in_brace > 0 => {
                    in_brace -= 1;
                    out.push(')');
                    idx += 1;
                }
                b'[' => {
                    out.push('[');
                    idx += 1;
                    class_state = GlobClassState::ClassStart;
                }
                _ => {
                    if let Some(ch) = raw.get(idx..).and_then(|tail| tail.chars().next()) {
                        if matches!(
                            ch,
                            '.' | '+' | '(' | ')' | '|' | '^' | '$' | '\\' | '{' | '}' | ']'
                        ) {
                            out.push('\\');
                        }
                        out.push(ch);
                        idx += ch.len_utf8();
                    } else {
                        break;
                    }
                }
            },
        }
    }
    out.push('$');
    CompilerString(out)
}

/// Worklist item for iterative syntax-fact and inline-regex collection.
enum ReadWorkItem<'a> {
    /// Inspect a `MatchValue` expression node.
    Value(&'a MatchValue),
    /// Inspect a window `Series` expression node.
    Series(&'a Series),
}

/// Collects syntax fact reads and inline regex patterns referenced by a value expression.
fn collect_val_reads<'a>(
    value: &'a MatchValue,
    reads: &mut BTreeSet<FactRead>,
    expr_patterns: &mut Vec<CompilerStr<'a>>,
) {
    let mut stack = vec![ReadWorkItem::Value(value)];
    while let Some(item) = stack.pop() {
        match item {
            ReadWorkItem::Series(series) => match series {
                Series::Column(slot, property) => reads.extend([FactRead {
                    slot: *slot,
                    property: *property,
                }]),
                Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                    stack.push(ReadWorkItem::Series(rhs));
                    stack.push(ReadWorkItem::Series(lhs));
                }
                Series::Value(expr) => stack.push(ReadWorkItem::Value(expr)),
                Series::Start(_) => {}
            },
            ReadWorkItem::Value(cur) => match cur {
                MatchValue::Read(slot, MatchProperty::Fact(property)) => {
                    reads.extend([FactRead {
                        slot: *slot,
                        property: *property,
                    }]);
                }
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                    stack.push(ReadWorkItem::Series(series));
                }
                MatchValue::CountMatches(inner, pat) | MatchValue::DistinctMatches(inner, pat) => {
                    expr_patterns.push(CompilerStr(pat.as_ref()));
                    stack.push(ReadWorkItem::Value(inner));
                }
                MatchValue::Tuple(items) => {
                    stack.extend(items.iter().rev().map(ReadWorkItem::Value));
                }
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner)
                | MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner)
                | MatchValue::PriorCountInFile(inner)
                | MatchValue::CountInFile(inner) => stack.push(ReadWorkItem::Value(inner)),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    stack.push(ReadWorkItem::Value(rhs));
                    stack.push(ReadWorkItem::Value(lhs));
                }
                MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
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
}

/// Compiles the regex or glob matcher for `cond`, if its comparison requires one.
fn compile_cond_regex(cond: &MatchCondition) -> Result<ConditionRegex, DirectCompileError> {
    if matches!(cond.comparison, Comparison::Matches | Comparison::Excludes) {
        let MatchValue::Bytes(pat) = &cond.right else {
            return Err(DirectCompileError::InvalidRegex);
        };
        Ok(ConditionRegex::Pattern(Box::new(
            regex_opt::compile_compiled_regex(CompilerStr(pat.as_ref()))?,
        )))
    } else if matches!(cond.comparison, Comparison::Glob | Comparison::NotGlob) {
        let pattern = match &cond.right {
            MatchValue::Bytes(pat) => glob_pattern_to_regex(CompilerStr(pat.as_ref())),
            MatchValue::ByteSet(pats) => {
                let mut combined = String::from(GLOB_GROUP_OPEN);
                for (idx, pat) in pats.iter().enumerate() {
                    if idx > 0 {
                        combined.push_str(GLOB_ALT_SEP);
                    }
                    combined.push_str(&glob_pattern_to_regex(CompilerStr(pat.as_ref())).0);
                }
                combined.push_str(GLOB_ALT_CLOSE);
                CompilerString(combined)
            }
            MatchValue::Path(_)
            | MatchValue::Tuple(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Concat(..)
            | MatchValue::Lower(_)
            | MatchValue::NaturalKey(_)
            | MatchValue::CharLen(_)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_)
            | MatchValue::Add(..)
            | MatchValue::Subtract(..) => return Err(DirectCompileError::InvalidRegex),
        };
        Ok(ConditionRegex::Pattern(Box::new(
            regex_opt::compile_compiled_regex(CompilerStr(&pattern.0))?,
        )))
    } else {
        Ok(ConditionRegex::None)
    }
}

/// Encodes a single tuple-set row into length-prefixed canonical bytes inside `buf`.
fn encode_tuple_row(row: &[WordText], buf: &mut Vec<u8>) -> Result<(), DirectCompileError> {
    for col in row {
        let bytes = col.as_ref().as_bytes();
        let Ok(len) = u32::try_from(bytes.len()) else {
            return Err(DirectCompileError::InvalidRegex);
        };
        buf.push(0x01_u8);
        buf.extend_from_slice(&len.to_le_bytes());
        buf.extend_from_slice(bytes);
    }
    Ok(())
}

/// Compiles a single `MatchCondition`, including regexes, tuple-set indexes, and fact reads.
pub(super) fn compile_cond(cond: &MatchCondition) -> Result<CompiledCondition, DirectCompileError> {
    let regex = compile_cond_regex(cond)?;
    let mut reads = BTreeSet::new();
    let mut expr_patterns = Vec::new();
    collect_val_reads(&cond.left, &mut reads, &mut expr_patterns);
    collect_val_reads(&cond.right, &mut reads, &mut expr_patterns);
    let expr_regexes = expr_patterns
        .iter()
        .map(|pat| match CompiledByteRegex::new(pat.0) {
            Ok(compiled) => Ok(CompiledRegex::Full(Box::new(FullRegexData {
                regex: compiled,
                min_len: 0,
                first_byte: [u64::MAX; 2],
                has_first_byte: Flag::Lowered,
            }))),
            Err(_) => Err(DirectCompileError::InvalidRegex),
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_boxed_slice();
    let tuple_set = if matches!(cond.comparison, Comparison::In | Comparison::NotIn)
        && let MatchValue::TupleSet(rows) = &cond.right
    {
        let mut set = FxHashSet::default();
        let mut buf = Vec::new();
        for row in rows {
            buf.clear();
            encode_tuple_row(row, &mut buf)?;
            set.extend([buf.as_slice().into()]);
        }
        CompiledTupleSet::Indexed(Box::new(set))
    } else {
        CompiledTupleSet::None
    };
    Ok(CompiledCondition {
        condition: cond.clone(),
        regex,
        tuple_set,
        expr_regexes,
        reads: reads.into_iter().collect(),
    })
}

/// Finds the `MatchElement` kind of the structural node binding `slot`.
fn find_slot_element(shape: &StructuralMatch, slot: Count) -> ControlFlow<MatchElement> {
    let target = if slot == Count(0) {
        CaptureMode::Project
    } else {
        CaptureMode::Operand(slot)
    };
    let mut stack = vec![shape];
    while let Some(cur) = stack.pop() {
        if cur.capture == target {
            return ControlFlow::Break(cur.element);
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
    ControlFlow::Continue(())
}

/// Returns [`Flag::Raised`] if `val` is a permitted target for regex matching.
fn is_regex_target_allowed(root: &StructuralMatch, mut val: &MatchValue) -> Flag {
    while let MatchValue::Lower(inner)
    | MatchValue::NaturalKey(inner)
    | MatchValue::FirstInFile(inner)
    | MatchValue::PrevInFile(inner) = val
    {
        val = inner;
    }
    let ok = matches!(
        val,
        MatchValue::Between(..)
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
                            | SyntaxProperty::NumericSuffix
                    )
            )
    ) || matches!(
        val,
        MatchValue::Read(slot, MatchProperty::Text)
            if matches!(
                find_slot_element(root, *slot),
                ControlFlow::Break(MatchElement::Token | MatchElement::Line | MatchElement::File)
            )
    );
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Returns [`Flag::Raised`] if any nested `CountMatches` or `DistinctMatches` targets a disallowed value.
fn val_has_bad_count_matches(root: &StructuralMatch, value: &MatchValue) -> Flag {
    let mut stack = vec![value];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::CountMatches(inner, _) | MatchValue::DistinctMatches(inner, _) => {
                if is_regex_target_allowed(root, inner) == Flag::Lowered {
                    return Flag::Raised;
                }
                stack.push(inner);
            }
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner))
            | MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    Flag::Lowered
}

/// Validates that regex comparisons and regex-counting expressions target allowed values.
pub(super) fn validate_cond_regex(
    root: &StructuralMatch,
    cond: &MatchCondition,
) -> Result<(), DirectCompileError> {
    if matches!(cond.comparison, Comparison::Matches | Comparison::Excludes)
        && is_regex_target_allowed(root, &cond.left) == Flag::Lowered
    {
        return Err(DirectCompileError::InvalidRegex);
    }
    if val_has_bad_count_matches(root, &cond.left) == Flag::Raised
        || val_has_bad_count_matches(root, &cond.right) == Flag::Raised
    {
        Err(DirectCompileError::InvalidRegex)
    } else {
        Ok(())
    }
}

/// Returns [`Flag::Raised`] if `value` references any collection-expanded slot in `cols`.
fn val_touches_cols(value: &MatchValue, cols: &BTreeSet<Count>) -> Flag {
    let mut stack = vec![value];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(slot, _)
            | MatchValue::LeadingGap(slot)
            | MatchValue::TrailingGap(slot)
            | MatchValue::AncestorCount(slot, _)
            | MatchValue::ChildCount(slot, _) => {
                if cols.contains(slot) {
                    return Flag::Raised;
                }
            }
            MatchValue::Between(lhs, rhs) => {
                if cols.contains(lhs) || cols.contains(rhs) {
                    return Flag::Raised;
                }
            }
            MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner))
            | MatchValue::StripPrefix(inner, _)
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
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    Flag::Lowered
}

/// Assigns an evaluation stage priority to `cond` so cheaper conditions run before CFG/window ones.
pub(super) fn cond_stage(cond: &CompiledCondition, cols: &BTreeSet<Count>) -> Count {
    if classify::has_win(&cond.condition.left) == Flag::Raised
        || classify::has_win(&cond.condition.right) == Flag::Raised
    {
        return Count(6);
    }
    if cond
        .reads
        .iter()
        .any(|read| classify::is_flow(read.property) == Flag::Raised)
    {
        return Count(5);
    }
    if cond
        .reads
        .iter()
        .any(|read| classify::is_col(read.property) == Flag::Raised)
    {
        return Count(3);
    }
    let hit = !cols.is_empty()
        && (val_touches_cols(&cond.condition.left, cols) == Flag::Raised
            || val_touches_cols(&cond.condition.right, cols) == Flag::Raised);
    if hit {
        Count(4)
    } else if cond.reads.is_empty() {
        Count(0)
    } else {
        Count(2)
    }
}
