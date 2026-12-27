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
use crate::direct_match::schema::internal::{
    CompiledTupleSet, ConditionMeta, ConditionRegex, FactRead,
};
use crate::direct_match::schema::{CompiledCondition, CompiledOrGroup};
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, MatchCondition, MatchElement, MatchProperty, MatchValue, OrBranches,
    Series, StructuralMatch,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::collections::BTreeSet;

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

/// Compiles disjunctive `or` groups and splits file-only groups from node-level groups.
pub(super) fn compile_or_groups(
    root: &StructuralMatch,
    groups: &[OrBranches],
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
                            let out = compile_or_cond(root, cond)?;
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

/// Reusable regex buffer translating path glob patterns directly without per-glob allocations.
struct GlobRegexBuf {
    /// Accumulated anchored regular expression string.
    out: String,
}

impl GlobRegexBuf {
    /// Appends an anchored regular expression translation of `glob` into `self.out`.
    fn push_glob(&mut self, glob: CompilerStr<'_>) {
        let raw = glob.0;
        self.out.push('^');
        let bytes = raw.as_bytes();
        let mut idx = 0;
        let mut in_brace = 0_usize;
        let mut class_state = GlobClassState::Normal;
        while let Some(&byte) = bytes.get(idx) {
            match class_state {
                GlobClassState::ClassStart if byte == b'!' => {
                    self.out.push('^');
                    idx += 1;
                    class_state = GlobClassState::InClass;
                }
                GlobClassState::ClassStart | GlobClassState::InClass => {
                    if byte == b']' {
                        self.out.push(']');
                        idx += 1;
                        class_state = GlobClassState::Normal;
                    } else if let Some(ch) = raw.get(idx..).and_then(|tail| tail.chars().next()) {
                        self.out.push(ch);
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
                                self.out.push_str(GLOB_STAR_STAR_SLASH);
                                idx += 3;
                            } else {
                                self.out.push_str(GLOB_STAR_STAR);
                                idx += 2;
                            }
                        } else {
                            self.out.push_str(GLOB_STAR);
                            idx += 1;
                        }
                    }
                    b'?' => {
                        self.out.push_str(GLOB_QMARK);
                        idx += 1;
                    }
                    b'{' => {
                        in_brace += 1;
                        self.out.push_str(GLOB_GROUP_OPEN);
                        idx += 1;
                    }
                    b',' if in_brace > 0 => {
                        self.out.push('|');
                        idx += 1;
                    }
                    b'}' if in_brace > 0 => {
                        in_brace -= 1;
                        self.out.push(')');
                        idx += 1;
                    }
                    b'[' => {
                        self.out.push('[');
                        idx += 1;
                        class_state = GlobClassState::ClassStart;
                    }
                    _ => {
                        if let Some(ch) = raw.get(idx..).and_then(|tail| tail.chars().next()) {
                            if matches!(
                                ch,
                                '.' | '+' | '(' | ')' | '|' | '^' | '$' | '\\' | '{' | '}' | ']'
                            ) {
                                self.out.push('\\');
                            }
                            self.out.push(ch);
                            idx += ch.len_utf8();
                        } else {
                            break;
                        }
                    }
                },
            }
        }
        self.out.push('$');
    }
}

/// Worklist item for iterative syntax-fact, metadata, and inline-regex collection.
enum ReadWorkItem<'a> {
    /// Inspect a `MatchValue` expression node (`in_series` tracks nesting inside `Maximum`/`DistinctCount`).
    Value(&'a MatchValue, Flag),
    /// Inspect a window `Series` expression node.
    Series(&'a Series),
}

/// Stateful collector gathering syntax fact reads, static condition metadata, and inline regex patterns.
struct ValReadCollector<'a> {
    /// Deduplicated set of syntax fact reads.
    reads: BTreeSet<FactRead>,
    /// Deduplicated set of capture slots reading `MatchProperty::Op`.
    op_slots: BTreeSet<Count>,
    /// Inline regex patterns from `CountMatches`/`DistinctMatches`.
    expr_patterns: Vec<CompilerStr<'a>>,
    /// Raised when any subexpression requires physical line-start offsets.
    needs_lines: Flag,
    /// Raised when any subexpression reads `ChildCount`.
    has_child_counts: Flag,
    /// Raised when any subexpression uses `Maximum` or `DistinctCount`.
    has_group_win: Flag,
    /// Raised when any non-series subexpression uses a file-stream operator.
    has_file_stream: Flag,
    /// Reusable traversal worklist stack.
    stack: Vec<ReadWorkItem<'a>>,
}

impl<'a> ValReadCollector<'a> {
    /// Collects syntax fact reads, static metadata flags, and inline regex patterns referenced by `value`.
    fn collect(&mut self, value: &'a MatchValue) {
        self.stack.clear();
        if self.stack.capacity() > 64 {
            self.stack.shrink_to(64);
        }
        self.stack.push(ReadWorkItem::Value(value, Flag::Lowered));
        while let Some(item) = self.stack.pop() {
            match item {
                ReadWorkItem::Series(series) => match series {
                    Series::Column(slot, property) => self.reads.extend([FactRead {
                        slot: *slot,
                        property: *property,
                    }]),
                    Series::Difference(lhs, rhs) | Series::PriorMax(lhs, rhs) => {
                        self.stack.push(ReadWorkItem::Series(rhs));
                        self.stack.push(ReadWorkItem::Series(lhs));
                    }
                    Series::Value(expr) => self.stack.push(ReadWorkItem::Value(expr, Flag::Raised)),
                    Series::Start(_) => {}
                },
                ReadWorkItem::Value(cur, in_series) => match cur {
                    MatchValue::Read(slot, MatchProperty::Fact(property)) => {
                        self.reads.extend([FactRead {
                            slot: *slot,
                            property: *property,
                        }]);
                    }
                    MatchValue::Read(slot, MatchProperty::Op) => {
                        self.op_slots.extend([*slot]);
                    }
                    MatchValue::Read(
                        _,
                        MatchProperty::Line
                        | MatchProperty::EndLine
                        | MatchProperty::Column
                        | MatchProperty::FileLines,
                    ) => self.needs_lines = Flag::Raised,
                    MatchValue::ChildCount(..) => self.has_child_counts = Flag::Raised,
                    MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                        self.has_group_win = Flag::Raised;
                        self.stack.push(ReadWorkItem::Series(series));
                    }
                    MatchValue::FirstInFile(inner)
                    | MatchValue::PrevInFile(inner)
                    | MatchValue::PriorCountInFile(inner)
                    | MatchValue::CountInFile(inner) => {
                        if in_series == Flag::Lowered {
                            self.has_file_stream = Flag::Raised;
                        }
                        self.stack.push(ReadWorkItem::Value(inner, in_series));
                    }
                    MatchValue::CountMatches(inner, pat)
                    | MatchValue::DistinctMatches(inner, pat) => {
                        self.expr_patterns.push(CompilerStr(pat.as_ref()));
                        self.stack.push(ReadWorkItem::Value(inner, in_series));
                    }
                    MatchValue::Tuple(items) => {
                        self.stack.extend(
                            items
                                .iter()
                                .rev()
                                .map(|it| ReadWorkItem::Value(it, in_series)),
                        );
                    }
                    MatchValue::StripPrefix(inner, _)
                    | MatchValue::StripSuffix(inner, _)
                    | MatchValue::Lower(inner)
                    | MatchValue::NaturalKey(inner)
                    | MatchValue::CharLen(inner) => {
                        self.stack.push(ReadWorkItem::Value(inner, in_series));
                    }
                    MatchValue::Concat(lhs, rhs)
                    | MatchValue::Add(lhs, rhs)
                    | MatchValue::Subtract(lhs, rhs) => {
                        self.stack.push(ReadWorkItem::Value(rhs, in_series));
                        self.stack.push(ReadWorkItem::Value(lhs, in_series));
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
            MatchValue::Bytes(pat) => {
                let mut buf = GlobRegexBuf {
                    out: String::with_capacity(pat.as_ref().len() * 2 + 2),
                };
                buf.push_glob(CompilerStr(pat.as_ref()));
                CompilerString(buf.out)
            }
            MatchValue::ByteSet(pats) => {
                let cap: usize = pats.iter().map(|pat| pat.as_ref().len() * 2 + 4).sum();
                let mut buf = GlobRegexBuf {
                    out: String::with_capacity(cap + GLOB_GROUP_OPEN.len() + GLOB_ALT_CLOSE.len()),
                };
                buf.out.push_str(GLOB_GROUP_OPEN);
                for (idx, pat) in pats.iter().enumerate() {
                    if idx > 0 {
                        buf.out.push_str(GLOB_ALT_SEP);
                    }
                    buf.push_glob(CompilerStr(pat.as_ref()));
                }
                buf.out.push_str(GLOB_ALT_CLOSE);
                CompilerString(buf.out)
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

/// Reusable encoder serializing tuple-set rows into length-prefixed canonical byte keys.
struct TupleRowEncoder {
    /// Reusable byte buffer cleared per encoded row.
    buf: Vec<u8>,
}

impl TupleRowEncoder {
    /// Encodes a single tuple-set row into `self.buf` and returns the encoded slice.
    fn encode(&mut self, row: &[WordText]) -> Result<&[u8], DirectCompileError> {
        self.buf.clear();
        if self.buf.capacity() > 256 {
            self.buf.shrink_to(256);
        }
        for col in row {
            let bytes = col.as_ref().as_bytes();
            let Ok(len) = u32::try_from(bytes.len()) else {
                return Err(DirectCompileError::InvalidRegex);
            };
            self.buf.push(0x01_u8);
            self.buf.extend_from_slice(&len.to_le_bytes());
            self.buf.extend_from_slice(bytes);
        }
        Ok(&self.buf)
    }
}

/// Compiles a single `MatchCondition`, including regexes, tuple-set indexes, and fact reads.
pub(super) fn compile_cond(cond: &MatchCondition) -> Result<CompiledCondition, DirectCompileError> {
    let regex = compile_cond_regex(cond)?;
    let mut collector = ValReadCollector {
        reads: BTreeSet::new(),
        op_slots: BTreeSet::new(),
        expr_patterns: Vec::new(),
        needs_lines: Flag::Lowered,
        has_child_counts: Flag::Lowered,
        has_group_win: Flag::Lowered,
        has_file_stream: Flag::Lowered,
        stack: Vec::with_capacity(8),
    };
    collector.collect(&cond.left);
    collector.collect(&cond.right);
    let has_window =
        if collector.has_group_win == Flag::Raised || collector.has_file_stream == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    let expr_regexes = collector
        .expr_patterns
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
        let mut encoder = TupleRowEncoder {
            buf: Vec::with_capacity(64),
        };
        for row in rows {
            let row_bytes = encoder.encode(row)?;
            set.extend([row_bytes.into()]);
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
        reads: collector.reads.into_iter().collect(),
        meta: ConditionMeta {
            op_slots: collector.op_slots.into_iter().collect(),
            needs_lines: collector.needs_lines,
            has_child_counts: collector.has_child_counts,
            has_window,
            has_group_win: collector.has_group_win,
            has_file_stream: collector.has_file_stream,
        },
    })
}

/// Indexes each bound capture slot in `root` to its first encountered `MatchElement` in O(V) time.
fn collect_slot_elements(root: &StructuralMatch) -> FxHashMap<Count, MatchElement> {
    let mut elements = FxHashMap::default();
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        match cur.capture {
            CaptureMode::Project => {
                if !elements.contains_key(&Count(0)) {
                    elements.extend([(Count(0), cur.element)]);
                }
            }
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                if !elements.contains_key(&slot) {
                    elements.extend([(slot, cur.element)]);
                }
            }
            CaptureMode::Local => {}
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
    elements
}

/// Returns [`Flag::Raised`] if an unwrapped `val` is a permitted regex target.
fn is_unwrapped_regex_target_allowed(
    val: &MatchValue,
    slot_elements: &FxHashMap<Count, MatchElement>,
) -> Flag {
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
                slot_elements.get(slot),
                Some(MatchElement::Token | MatchElement::Line | MatchElement::File)
            )
    );
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Unified worklist item for single-pass regex target validation without nested traversals.
enum RegexCheckItem<'a> {
    /// Inspect a general expression for nested `CountMatches` / `DistinctMatches`.
    Expr(&'a MatchValue),
    /// Unwrap allowed wrappers on a regex target and validate its inner value.
    Target(&'a MatchValue),
}

/// Validates that regex comparisons and regex-counting expressions target allowed values.
pub(super) fn validate_cond_regex(
    root: &StructuralMatch,
    cond: &MatchCondition,
) -> Result<(), DirectCompileError> {
    let slot_elements = collect_slot_elements(root);
    let mut stack = Vec::with_capacity(8);
    if matches!(cond.comparison, Comparison::Matches | Comparison::Excludes) {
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
                    if is_unwrapped_regex_target_allowed(other, &slot_elements) == Flag::Lowered {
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
