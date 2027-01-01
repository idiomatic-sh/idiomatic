//! Condition, disjunctive `or` group, and regex-target compilation.

use super::super::types::PackRegexCache;
use super::{classify, regex_opt};
use crate::direct_match::concepts::compiler_shape::constants::{
    GLOB_ALT_CLOSE, GLOB_ALT_SEP, GLOB_GROUP_OPEN, GLOB_QMARK, GLOB_STAR, GLOB_STAR_STAR,
    GLOB_STAR_STAR_SLASH, RETAIN_CAP_LARGE, RETAIN_CAP_MEDIUM, TUPLE_COL_TAG,
};
use crate::direct_match::concepts::compiler_shape::schema::{
    ByteScratchBuf, CompiledOrCondOut, CompiledOrGroups, GlobClassState, OrGroupSplit,
    ReadWorkItem, RegexCheckItem, ValReadState,
};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerBytes, CompilerStr, CompilerString,
};
use crate::direct_match::concepts::program_ir::schema::{
    CompiledTupleSet, ConditionMeta, ConditionRegex, FactRead,
};
use crate::direct_match::concepts::vm_ir::schema::{CompiledRegex, FullRegexData};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledCondition, CompiledOrGroup};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchElement, MatchProperty, MatchValue, OrBranches,
    Series, StructuralMatch,
};
use ryo_relations::description::types::WordText;
use std::collections::BTreeSet;

impl PackRegexCache {
    /// Validates and compiles a single condition inside a disjunctive `or` branch.
    fn compile_or_cond(
        &mut self,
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
        let compiled = compile_cond(cond, self)?;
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

    /// Compiles the regex or glob matcher for `cond`, if its comparison requires one.
    fn compile_cond_regex(
        &mut self,
        cond: &MatchCondition,
    ) -> Result<ConditionRegex, DirectCompileError> {
        if matches!(cond.comparison, Comparison::Matches | Comparison::Excludes) {
            let MatchValue::Bytes(pat) = &cond.right else {
                return Err(DirectCompileError::InvalidRegex);
            };
            Ok(ConditionRegex::Pattern(Box::new(
                regex_opt::compile_compiled_regex(CompilerStr(pat.as_ref()), self)?,
            )))
        } else if matches!(cond.comparison, Comparison::Glob | Comparison::NotGlob) {
            let pattern = match &cond.right {
                MatchValue::Bytes(pat) => {
                    let mut buf = CompilerString(String::with_capacity(pat.as_ref().len() * 2 + 2));
                    push_glob(&mut buf, CompilerStr(pat.as_ref()));
                    buf
                }
                MatchValue::ByteSet(pats) => {
                    let cap: usize = pats.iter().map(|pat| pat.as_ref().len() * 2 + 4).sum();
                    let mut buf = CompilerString(String::with_capacity(
                        cap + GLOB_GROUP_OPEN.len() + GLOB_ALT_CLOSE.len(),
                    ));
                    buf.0.push_str(GLOB_GROUP_OPEN);
                    for (idx, pat) in pats.iter().enumerate() {
                        if idx > 0 {
                            buf.0.push_str(GLOB_ALT_SEP);
                        }
                        push_glob(&mut buf, CompilerStr(pat.as_ref()));
                    }
                    buf.0.push_str(GLOB_ALT_CLOSE);
                    buf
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
                regex_opt::compile_compiled_regex(CompilerStr(&pattern.0), self)?,
            )))
        } else {
            Ok(ConditionRegex::None)
        }
    }
}

/// Compiles disjunctive `or` groups and splits file-only groups from node-level groups.
pub(super) fn compile_or_groups(
    root: &StructuralMatch,
    groups: &[OrBranches],
    cache: &mut PackRegexCache,
) -> Result<CompiledOrGroups, DirectCompileError> {
    let mut file_groups = Vec::with_capacity(groups.len());
    let mut row_groups = Vec::with_capacity(groups.len());
    let mut needs_cfg = Flag::Lowered;
    let compiled_groups: Vec<(CompiledOrGroup, Flag, Flag)> = groups
        .iter()
        .map(|group| {
            let mut group_needs_cfg = Flag::Lowered;
            let mut group_file_only = Flag::Raised;
            let branches: Box<[Box<[CompiledCondition]>]> = group
                .0
                .iter()
                .map(|branch| {
                    branch
                        .iter()
                        .map(|cond| {
                            let out = cache.compile_or_cond(root, cond)?;
                            if out.needs_cfg == Flag::Raised {
                                group_needs_cfg = Flag::Raised;
                            }
                            if out.file_only == Flag::Lowered {
                                group_file_only = Flag::Lowered;
                            }
                            Ok(out.compiled)
                        })
                        .collect::<Result<Box<[CompiledCondition]>, DirectCompileError>>()
                })
                .collect::<Result<Box<[Box<[CompiledCondition]>]>, DirectCompileError>>()?;
            Ok((CompiledOrGroup(branches), group_needs_cfg, group_file_only))
        })
        .collect::<Result<Vec<_>, DirectCompileError>>()?;
    for (group, group_needs_cfg, group_file_only) in compiled_groups {
        if group_needs_cfg == Flag::Raised {
            needs_cfg = Flag::Raised;
        }
        if group_file_only == Flag::Raised {
            file_groups.push(group);
        } else {
            row_groups.push(group);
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

/// Appends an anchored regular expression translation of `glob` into `out`.
pub(super) fn push_glob(out: &mut CompilerString, glob: CompilerStr<'_>) {
    let raw = glob.0;
    out.0.push('^');
    let bytes = raw.as_bytes();
    let mut idx = 0;
    let mut in_brace = 0_usize;
    let mut class_state = GlobClassState::Normal;
    while let Some(&byte) = bytes.get(idx) {
        match class_state {
            GlobClassState::ClassStart if byte == b'!' => {
                out.0.push('^');
                idx += 1;
                class_state = GlobClassState::InClass;
            }
            GlobClassState::ClassStart | GlobClassState::InClass => {
                if byte == b']' {
                    out.0.push(']');
                    idx += 1;
                    class_state = GlobClassState::Normal;
                } else if let Some(ch) = raw.get(idx..).and_then(|tail| tail.chars().next()) {
                    out.0.push(ch);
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
                            out.0.push_str(GLOB_STAR_STAR_SLASH);
                            idx += 3;
                        } else {
                            out.0.push_str(GLOB_STAR_STAR);
                            idx += 2;
                        }
                    } else {
                        out.0.push_str(GLOB_STAR);
                        idx += 1;
                    }
                }
                b'?' => {
                    out.0.push_str(GLOB_QMARK);
                    idx += 1;
                }
                b'{' => {
                    in_brace += 1;
                    out.0.push_str(GLOB_GROUP_OPEN);
                    idx += 1;
                }
                b',' if in_brace > 0 => {
                    out.0.push('|');
                    idx += 1;
                }
                b'}' if in_brace > 0 => {
                    in_brace -= 1;
                    out.0.push(')');
                    idx += 1;
                }
                b'[' => {
                    out.0.push('[');
                    idx += 1;
                    class_state = GlobClassState::ClassStart;
                }
                _ => {
                    if let Some(ch) = raw.get(idx..).and_then(|tail| tail.chars().next()) {
                        if matches!(
                            ch,
                            '.' | '+' | '(' | ')' | '|' | '^' | '$' | '\\' | '{' | '}' | ']'
                        ) {
                            out.0.push('\\');
                        }
                        out.0.push(ch);
                        idx += ch.len_utf8();
                    } else {
                        break;
                    }
                }
            },
        }
    }
    out.0.push('$');
}

/// Collects syntax fact reads, static metadata flags, and inline regex patterns referenced by `value`.
pub(super) fn collect_val_reads<'a>(state: &mut ValReadState<'a>, value: &'a MatchValue) {
    state.stack.clear();
    if state.stack.capacity() > RETAIN_CAP_MEDIUM {
        state.stack.shrink_to(RETAIN_CAP_MEDIUM);
    }
    state.stack.push(ReadWorkItem::Value {
        value,
        in_series: Flag::Lowered,
    });
    while let Some(item) = state.stack.pop() {
        match item {
            ReadWorkItem::Series(series) => match series {
                Series::Column(slot, property) => state.reads.extend([FactRead {
                    slot: *slot,
                    property: *property,
                }]),
                Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                    state.stack.push(ReadWorkItem::Series(rhs));
                    state.stack.push(ReadWorkItem::Series(lhs));
                }
                Series::Value(expr) => state.stack.push(ReadWorkItem::Value {
                    value: expr,
                    in_series: Flag::Raised,
                }),
                Series::Start(_) => {}
            },
            ReadWorkItem::Value {
                value: cur,
                in_series,
            } => match cur {
                MatchValue::Read(slot, MatchProperty::Fact(property)) => {
                    state.reads.extend([FactRead {
                        slot: *slot,
                        property: *property,
                    }]);
                }
                MatchValue::Read(slot, MatchProperty::Op) => state.op_slots.extend([*slot]),
                MatchValue::Read(
                    _,
                    MatchProperty::Line
                    | MatchProperty::EndLine
                    | MatchProperty::Column
                    | MatchProperty::FileLines,
                ) => state.needs_lines = Flag::Raised,
                MatchValue::ChildCount(..) => state.has_child_counts = Flag::Raised,
                MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                    state.has_group_win = Flag::Raised;
                    state.stack.push(ReadWorkItem::Series(series));
                }
                MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner)
                | MatchValue::PriorCountInFile(inner)
                | MatchValue::CountInFile(inner) => {
                    if in_series == Flag::Lowered {
                        state.has_file_stream = Flag::Raised;
                    }
                    state.stack.push(ReadWorkItem::Value {
                        value: inner,
                        in_series,
                    });
                }
                MatchValue::CountMatches(inner, pat) | MatchValue::DistinctMatches(inner, pat) => {
                    state.expr_patterns.push(CompilerStr(pat.as_ref()));
                    state.stack.push(ReadWorkItem::Value {
                        value: inner,
                        in_series,
                    });
                }
                MatchValue::Tuple(items) => {
                    state
                        .stack
                        .extend(items.iter().rev().map(|it| ReadWorkItem::Value {
                            value: it,
                            in_series,
                        }))
                }
                MatchValue::StripPrefix(inner, _)
                | MatchValue::StripSuffix(inner, _)
                | MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::CharLen(inner) => {
                    state.stack.push(ReadWorkItem::Value {
                        value: inner,
                        in_series,
                    });
                }
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    state.stack.push(ReadWorkItem::Value {
                        value: rhs,
                        in_series,
                    });
                    state.stack.push(ReadWorkItem::Value {
                        value: lhs,
                        in_series,
                    });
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
                | MatchValue::AncestorCount(..) => {}
            },
        }
    }
}

/// Encodes a single tuple-set row into `buf` as length-prefixed bytes and returns the encoded slice.
pub(super) fn encode_tuple_row<'a>(
    buf: &'a mut ByteScratchBuf,
    row: &[WordText],
) -> Result<CompilerBytes<'a>, DirectCompileError> {
    buf.0.clear();
    if buf.0.capacity() > RETAIN_CAP_LARGE {
        buf.0.shrink_to(RETAIN_CAP_LARGE);
    }
    for col in row {
        let bytes = col.as_ref().as_bytes();
        let Ok(len) = u32::try_from(bytes.len()) else {
            return Err(DirectCompileError::InvalidRegex);
        };
        buf.0.push(TUPLE_COL_TAG);
        buf.0.extend_from_slice(&len.to_le_bytes());
        buf.0.extend_from_slice(bytes);
    }
    Ok(CompilerBytes(&buf.0))
}

/// Compiles a single `MatchCondition`, including cached regexes, tuple-set indexes, and fact reads.
pub(super) fn compile_cond(
    cond: &MatchCondition,
    cache: &mut PackRegexCache,
) -> Result<CompiledCondition, DirectCompileError> {
    let regex = cache.compile_cond_regex(cond)?;
    let mut state = ValReadState {
        reads: BTreeSet::new(),
        op_slots: BTreeSet::new(),
        expr_patterns: Vec::new(),
        needs_lines: Flag::Lowered,
        has_child_counts: Flag::Lowered,
        has_group_win: Flag::Lowered,
        has_file_stream: Flag::Lowered,
        stack: Vec::with_capacity(8),
    };
    collect_val_reads(&mut state, &cond.left);
    collect_val_reads(&mut state, &cond.right);
    let has_window = if state.has_group_win == Flag::Raised || state.has_file_stream == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    };
    let expr_regexes = state
        .expr_patterns
        .iter()
        .map(|&pat| {
            let compiled = regex_opt::compile_raw_regex_cached(pat, cache)?;
            Ok(CompiledRegex::Full(Box::new(FullRegexData {
                regex: compiled,
                min_len: 0,
                first_byte: [u64::MAX; 2],
                has_first_byte: Flag::Lowered,
            })))
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_boxed_slice();
    let tuple_set = if matches!(cond.comparison, Comparison::In | Comparison::NotIn)
        && let MatchValue::TupleSet(rows) = &cond.right
    {
        let mut set = FxHashSet::with_hasher(FxBuildHasher);
        let mut buf = ByteScratchBuf(Vec::with_capacity(RETAIN_CAP_MEDIUM));
        for row in rows {
            let row_bytes = encode_tuple_row(&mut buf, row)?;
            set.extend([row_bytes.0.into()]);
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
        reads: state.reads.into_iter().collect(),
        meta: ConditionMeta {
            op_slots: state.op_slots.into_iter().collect(),
            needs_lines: state.needs_lines,
            has_child_counts: state.has_child_counts,
            has_window,
            has_group_win: state.has_group_win,
            has_file_stream: state.has_file_stream,
        },
    })
}

/// Returns [`Flag::Raised`] if capture `target_slot` first binds a `Token`, `Line`, or `File` element.
fn slot_allows_text_regex(root: &StructuralMatch, target_slot: Count) -> Flag {
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        let matched = match cur.capture {
            CaptureMode::Project => target_slot == Count(0),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => slot == target_slot,
            CaptureMode::Local => false,
        };
        if matched {
            return if matches!(
                cur.element,
                MatchElement::Token | MatchElement::Line | MatchElement::File
            ) {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
    Flag::Lowered
}

/// Returns [`Flag::Raised`] if an unwrapped `val` is a permitted regex target.
fn is_unwrapped_regex_target_allowed(root: &StructuralMatch, val: &MatchValue) -> Flag {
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
            if slot_allows_text_regex(root, *slot) == Flag::Raised
    );
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Validates that regex comparisons and regex-counting expressions target allowed values.
pub(super) fn validate_cond_regex(
    root: &StructuralMatch,
    cond: &MatchCondition,
) -> Result<(), DirectCompileError> {
    let is_regex_cmp = matches!(cond.comparison, Comparison::Matches | Comparison::Excludes);
    if !is_regex_cmp
        && matches!(
            (&cond.left, &cond.right),
            (
                MatchValue::Read(..)
                    | MatchValue::Bytes(_)
                    | MatchValue::ByteSet(_)
                    | MatchValue::Number(_)
                    | MatchValue::Path(_),
                MatchValue::Read(..)
                    | MatchValue::Bytes(_)
                    | MatchValue::ByteSet(_)
                    | MatchValue::Number(_)
                    | MatchValue::Path(_)
            )
        )
    {
        return Ok(());
    }
    let mut stack = Vec::with_capacity(4);
    if is_regex_cmp {
        stack.push(RegexCheckItem::Target(&cond.left));
    }
    stack.push(RegexCheckItem::Expr(&cond.left));
    stack.push(RegexCheckItem::Expr(&cond.right));
    while let Some(item) = stack.pop() {
        match item {
            RegexCheckItem::Target(val) => match val {
                MatchValue::Lower(inner)
                | MatchValue::NaturalKey(inner)
                | MatchValue::FirstInFile(inner)
                | MatchValue::PrevInFile(inner) => stack.push(RegexCheckItem::Target(inner)),
                other @ (MatchValue::Path(_)
                | MatchValue::Bytes(_)
                | MatchValue::ByteSet(_)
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
                | MatchValue::CharLen(_)
                | MatchValue::CountMatches(..)
                | MatchValue::DistinctMatches(..)
                | MatchValue::AncestorCount(..)
                | MatchValue::ChildCount(..)
                | MatchValue::Maximum(_)
                | MatchValue::DistinctCount(_)
                | MatchValue::PriorCountInFile(_)
                | MatchValue::CountInFile(_)
                | MatchValue::Add(..)
                | MatchValue::Subtract(..)) => {
                    if is_unwrapped_regex_target_allowed(root, other) == Flag::Lowered {
                        return Err(DirectCompileError::InvalidRegex);
                    }
                }
            },
            RegexCheckItem::Expr(cur) => match cur {
                MatchValue::CountMatches(inner, _) | MatchValue::DistinctMatches(inner, _) => {
                    stack.push(RegexCheckItem::Target(inner));
                    stack.push(RegexCheckItem::Expr(inner));
                }
                MatchValue::Tuple(items) => {
                    stack.extend(items.iter().map(RegexCheckItem::Expr));
                }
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
                | MatchValue::CountInFile(inner) => stack.push(RegexCheckItem::Expr(inner)),
                MatchValue::Concat(lhs, rhs)
                | MatchValue::Add(lhs, rhs)
                | MatchValue::Subtract(lhs, rhs) => {
                    stack.push(RegexCheckItem::Expr(rhs));
                    stack.push(RegexCheckItem::Expr(lhs));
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
            },
        }
    }
    Ok(())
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
