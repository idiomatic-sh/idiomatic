//! Shared regex/glob validation and `regex-syntax` HIR constant-capture analysis.
//!
//! Used by both `compare_plan` logical validation and `ryo_operators` physical compilation so
//! accepted logical queries never fail physical regex/glob compilation and constant-output
//! regex captures (such as `capture(x, "^()")`) cannot pass as discriminating join keys.

use super::super::errors::ComparePlanError;
use crate::pattern_plan::types::{
    Comparison, EdgePath, EmissionPolicy, MatchClause, MatchCondition, MatchValue, Series,
    StructuralFactValue, StructuralMatch, StructuralTest,
};
use regex::Regex as TextRegex;
use regex::bytes::Regex as BytesRegex;
use regex_syntax::hir::{Class, Hir, HirKind};
use ryo_ryoql::query_tokens::types::WordText;

/// Maximum repeated constant literal byte length expanded during HIR constancy analysis.
const MAX_CONST_EXPAND_BYTES: usize = 256_usize;

/// Classification of the string output produced by a regex `capture(expr, pattern)` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureConstancy {
    /// Capture group can produce at least two distinct output strings across inputs.
    Dynamic,
    /// Capture group can match at most one fixed UTF-8 string across all inputs (e.g. `""` or `"foo"`).
    ConstantText(Box<str>),
    /// Capture group can never match or only produces one fixed non-UTF-8 / oversized byte sequence.
    ConstantOpaque,
}

/// Internal HIR evaluation lattice for constant-output analysis.
#[derive(Clone, Debug, PartialEq, Eq)]
enum HirConstEval {
    /// Sub-expression can produce at least two distinct byte sequences.
    Dynamic,
    /// Sub-expression has an empty language (matches no string at all).
    Unmatchable,
    /// Sub-expression matches at most one exact byte sequence.
    Exact(Vec<u8>),
    /// Sub-expression matches at most one fixed byte sequence exceeding `MAX_CONST_EXPAND_BYTES`.
    FixedOversized,
}

/// Result of searching a regex HIR for explicit capture group 1.
enum GroupOneLookup<'a> {
    /// Pattern contains no explicit capture group 1; whole match (group 0) is captured.
    Absent,
    /// Found explicit capture group 1 sub-expression.
    Found(&'a Hir),
}

/// Convert a wildcard glob pattern (`*`, `**`, `?`, `{a,b}`) into an anchored regex string.
#[must_use]
pub fn glob_to_regex_source(glob: &str) -> String {
    let mut out = String::with_capacity(glob.len().saturating_mul(2_usize).saturating_add(2_usize));
    out.push('^');
    let bytes = glob.as_bytes();
    let mut pos = 0_usize;
    let mut brace_depth = 0_usize;
    while let Some(&byte) = bytes.get(pos) {
        match byte {
            b'*' => {
                if bytes.get(pos + 1_usize) == Some(&b'*') {
                    if bytes.get(pos + 2_usize) == Some(&b'/') {
                        out.push_str("(?:.*/)?");
                        pos += 3_usize;
                    } else {
                        out.push_str(".*");
                        pos += 2_usize;
                    }
                } else {
                    out.push_str("[^/]*");
                    pos += 1_usize;
                }
            }
            b'?' => {
                out.push_str("[^/]");
                pos += 1_usize;
            }
            b'{' => {
                brace_depth += 1_usize;
                out.push_str("(?:");
                pos += 1_usize;
            }
            b'}' if brace_depth > 0_usize => {
                brace_depth -= 1_usize;
                out.push(')');
                pos += 1_usize;
            }
            b',' if brace_depth > 0_usize => {
                out.push('|');
                pos += 1_usize;
            }
            b'.' | b'+' | b'(' | b')' | b'|' | b'^' | b'$' | b'[' | b']' | b'\\' => {
                out.push('\\');
                out.push(char::from(byte));
                pos += 1_usize;
            }
            _ => {
                if let Some(ch) = glob.get(pos..).and_then(|rest| rest.chars().next()) {
                    out.push(ch);
                    pos += ch.len_utf8();
                } else {
                    pos += 1_usize;
                }
            }
        }
    }
    out.push('$');
    out
}

/// Validate a UTF-8 text regular expression using the exact `regex::Regex` compiler.
///
/// # Errors
/// Returns `ComparePlanError::InvalidRegex` if `pattern` fails `regex::Regex::new`.
pub fn validate_text_regex(pattern: &str) -> Result<(), ComparePlanError> {
    if let Err(err) = TextRegex::new(pattern) {
        drop(err);
        return Err(ComparePlanError::InvalidRegex(WordText::from(pattern)));
    }
    Ok(())
}

/// Validate a byte regular expression using the exact `regex::bytes::Regex` compiler.
///
/// # Errors
/// Returns `ComparePlanError::InvalidRegex` if `pattern` fails `regex::bytes::Regex::new`.
pub fn validate_byte_regex(pattern: &str) -> Result<(), ComparePlanError> {
    if let Err(err) = BytesRegex::new(pattern) {
        drop(err);
        return Err(ComparePlanError::InvalidRegex(WordText::from(pattern)));
    }
    Ok(())
}

/// Validate a single glob pattern using `glob_to_regex_source` and `regex::Regex::new`.
///
/// # Errors
/// Returns `ComparePlanError::InvalidRegex` if the compiled glob regex is invalid.
pub fn validate_glob_pattern(glob: &str) -> Result<(), ComparePlanError> {
    let source = glob_to_regex_source(glob);
    if let Err(err) = TextRegex::new(source.as_str()) {
        drop(err);
        return Err(ComparePlanError::InvalidRegex(WordText::from(glob)));
    }
    Ok(())
}

/// Validate a set of glob patterns using the exact alternation compiled at execution time.
///
/// # Errors
/// Returns `ComparePlanError::InvalidRegex` if the compiled glob alternation regex is invalid.
pub fn validate_glob_set(globs: &[WordText]) -> Result<(), ComparePlanError> {
    if globs.is_empty() {
        return Ok(());
    }
    let mut combined = String::from("(?:");
    for (idx, glob) in globs.iter().enumerate() {
        if idx > 0 {
            combined.push('|');
        }
        let part = glob_to_regex_source(glob.as_ref());
        combined.push_str(part.as_str());
    }
    combined.push(')');
    if let Err(err) = TextRegex::new(combined.as_str()) {
        drop(err);
        return Err(ComparePlanError::InvalidRegex(WordText::from(
            combined.as_str(),
        )));
    }
    Ok(())
}

/// Locate explicit capture group 1 inside a parsed `Hir`.
fn find_capture_group_one(hir: &Hir) -> GroupOneLookup<'_> {
    let mut stack = vec![hir];
    while let Some(cur) = stack.pop() {
        match cur.kind() {
            HirKind::Capture(cap) => {
                if cap.index == 1_u32 {
                    return GroupOneLookup::Found(&cap.sub);
                }
                stack.push(&cap.sub);
            }
            HirKind::Repetition(rep) => stack.push(&rep.sub),
            HirKind::Concat(subs) | HirKind::Alternation(subs) => {
                stack.extend(subs.iter().rev());
            }
            HirKind::Empty | HirKind::Literal(_) | HirKind::Class(_) | HirKind::Look(_) => {}
        }
    }
    GroupOneLookup::Absent
}

/// Evaluate whether a `Class` HIR node matches zero, one, or multiple distinct characters/bytes.
fn eval_class_const(class: &Class) -> HirConstEval {
    match class {
        Class::Unicode(unicode) => {
            let ranges = unicode.ranges();
            let Some(only) = ranges.first() else {
                return HirConstEval::Unmatchable;
            };
            if ranges.len() == 1_usize && only.start() == only.end() {
                let mut buf = [0_u8; 4];
                let encoded = only.start().encode_utf8(&mut buf);
                HirConstEval::Exact(encoded.as_bytes().to_vec())
            } else {
                HirConstEval::Dynamic
            }
        }
        Class::Bytes(bytes) => {
            let ranges = bytes.ranges();
            let Some(only) = ranges.first() else {
                return HirConstEval::Unmatchable;
            };
            if ranges.len() == 1_usize && only.start() == only.end() {
                HirConstEval::Exact(vec![only.start()])
            } else {
                HirConstEval::Dynamic
            }
        }
    }
}

/// Evaluate a leaf HIR node (`Empty`, `Look`, `Literal`, or `Class`) for constant output.
fn eval_hir_leaf(hir: &Hir) -> HirConstEval {
    match hir.kind() {
        HirKind::Empty | HirKind::Look(_) => HirConstEval::Exact(Vec::new()),
        HirKind::Literal(lit) => {
            if lit.0.len() > MAX_CONST_EXPAND_BYTES {
                HirConstEval::FixedOversized
            } else {
                HirConstEval::Exact(lit.0.to_vec())
            }
        }
        HirKind::Class(class) => eval_class_const(class),
        HirKind::Capture(_)
        | HirKind::Concat(_)
        | HirKind::Alternation(_)
        | HirKind::Repetition(_) => HirConstEval::Dynamic,
    }
}

/// Construct an empty-string exact evaluation result outside loop bodies.
const fn empty_exact_eval() -> HirConstEval {
    HirConstEval::Exact(Vec::new())
}

/// Worklist step for iterative post-order HIR constancy evaluation.
enum HirEvalWork<'a> {
    /// Descend into a HIR sub-expression.
    Visit(&'a Hir),
    /// Combine the last `usize` evaluation results as a concatenation.
    FinishConcat(usize),
    /// Combine the last `usize` evaluation results as an alternation.
    FinishAlternation(usize),
    /// Combine the top evaluation result with a repetition envelope.
    FinishRepetition(&'a regex_syntax::hir::Repetition),
}

/// Evaluate whether `hir` can match at most one fixed byte string across all inputs.
fn eval_hir_const(hir: &Hir) -> HirConstEval {
    let mut work = vec![HirEvalWork::Visit(hir)];
    let mut values = Vec::new();
    while let Some(step) = work.pop() {
        match step {
            HirEvalWork::Visit(cur) => match cur.kind() {
                HirKind::Empty | HirKind::Look(_) | HirKind::Literal(_) | HirKind::Class(_) => {
                    values.push(eval_hir_leaf(cur));
                }
                HirKind::Capture(cap) => work.push(HirEvalWork::Visit(&cap.sub)),
                HirKind::Concat(subs) => {
                    work.push(HirEvalWork::FinishConcat(subs.len()));
                    work.extend(subs.iter().rev().map(HirEvalWork::Visit));
                }
                HirKind::Alternation(subs) => {
                    work.push(HirEvalWork::FinishAlternation(subs.len()));
                    work.extend(subs.iter().rev().map(HirEvalWork::Visit));
                }
                HirKind::Repetition(rep) => {
                    if rep.min == 0_u32 && rep.max == Some(0_u32) {
                        values.push(empty_exact_eval());
                    } else {
                        work.push(HirEvalWork::FinishRepetition(rep));
                        work.push(HirEvalWork::Visit(&rep.sub));
                    }
                }
            },
            HirEvalWork::FinishConcat(count) => combine_concat_const(&mut values, count),
            HirEvalWork::FinishAlternation(count) => combine_alternation_const(&mut values, count),
            HirEvalWork::FinishRepetition(rep) => {
                if let Some(sub_val) = values.pop() {
                    values.push(combine_repetition_const(rep, sub_val));
                }
            }
        }
    }
    values.pop().unwrap_or(HirConstEval::Dynamic)
}

/// Combine constant-output results across a `HirKind::Concat` sequence.
fn combine_concat_const(values: &mut Vec<HirConstEval>, count: usize) {
    let start = values.len().saturating_sub(count);
    let mut acc = Vec::new();
    let mut saw_unmatchable = 0_u8;
    let mut saw_dynamic = 0_u8;
    let mut saw_oversized = 0_u8;
    for item in values.drain(start..) {
        match item {
            HirConstEval::Unmatchable => {
                saw_unmatchable = 1_u8;
            }
            HirConstEval::Dynamic => {
                saw_dynamic = 1_u8;
            }
            HirConstEval::FixedOversized => {
                saw_oversized = 1_u8;
            }
            HirConstEval::Exact(bytes) => {
                if saw_unmatchable == 0_u8 && saw_dynamic == 0_u8 && saw_oversized == 0_u8 {
                    if acc.len().saturating_add(bytes.len()) > MAX_CONST_EXPAND_BYTES {
                        saw_oversized = 1_u8;
                    } else {
                        acc.extend_from_slice(&bytes);
                    }
                }
            }
        }
    }
    let combined = if saw_unmatchable != 0_u8 {
        HirConstEval::Unmatchable
    } else if saw_dynamic != 0_u8 {
        HirConstEval::Dynamic
    } else if saw_oversized != 0_u8 {
        HirConstEval::FixedOversized
    } else {
        HirConstEval::Exact(acc)
    };
    values.push(combined);
}

/// Combine constant-output results across a `HirKind::Alternation` branch list.
fn combine_alternation_const(values: &mut Vec<HirConstEval>, count: usize) {
    let start = values.len().saturating_sub(count);
    let mut chosen = HirConstEval::Unmatchable;
    for item in values.drain(start..) {
        if chosen == HirConstEval::Dynamic {
            continue;
        }
        match item {
            HirConstEval::Unmatchable => {}
            HirConstEval::Dynamic | HirConstEval::FixedOversized => {
                chosen = HirConstEval::Dynamic;
            }
            HirConstEval::Exact(bytes) => match &chosen {
                HirConstEval::Unmatchable => {
                    chosen = HirConstEval::Exact(bytes);
                }
                HirConstEval::Exact(prev) if prev == &bytes => {}
                HirConstEval::Exact(_) | HirConstEval::Dynamic | HirConstEval::FixedOversized => {
                    chosen = HirConstEval::Dynamic;
                }
            },
        }
    }
    values.push(chosen);
}

/// Combine constant-output behavior of a `HirKind::Repetition` node with its evaluated body.
fn combine_repetition_const(
    rep: &regex_syntax::hir::Repetition,
    sub_val: HirConstEval,
) -> HirConstEval {
    match sub_val {
        HirConstEval::Unmatchable => {
            if rep.min == 0_u32 {
                HirConstEval::Exact(Vec::new())
            } else {
                HirConstEval::Unmatchable
            }
        }
        HirConstEval::Dynamic => HirConstEval::Dynamic,
        HirConstEval::FixedOversized => {
            if rep.max == Some(rep.min) {
                HirConstEval::FixedOversized
            } else {
                HirConstEval::Dynamic
            }
        }
        HirConstEval::Exact(bytes) => {
            if bytes.is_empty() {
                return HirConstEval::Exact(Vec::new());
            }
            if rep.max != Some(rep.min) {
                return HirConstEval::Dynamic;
            }
            let Ok(count) = usize::try_from(rep.min) else {
                return HirConstEval::FixedOversized;
            };
            if bytes.len().saturating_mul(count) > MAX_CONST_EXPAND_BYTES {
                return HirConstEval::FixedOversized;
            }
            let mut repeated = Vec::with_capacity(bytes.len().saturating_mul(count));
            for _ in 0_usize..count {
                repeated.extend_from_slice(&bytes);
            }
            HirConstEval::Exact(repeated)
        }
    }
}

/// Inspect `pattern` using `regex-syntax` HIR to determine whether `capture(x, pattern)` can only
/// produce a single constant output string (or `Absent`), making it degenerate as a join key.
#[must_use]
pub fn classify_capture_constancy(pattern: &str) -> CaptureConstancy {
    let Ok(hir) = regex_syntax::parse(pattern) else {
        return CaptureConstancy::ConstantOpaque;
    };
    let target = match find_capture_group_one(&hir) {
        GroupOneLookup::Found(sub) => sub,
        GroupOneLookup::Absent => &hir,
    };
    match eval_hir_const(target) {
        HirConstEval::Dynamic => CaptureConstancy::Dynamic,
        HirConstEval::Unmatchable | HirConstEval::FixedOversized => {
            CaptureConstancy::ConstantOpaque
        }
        HirConstEval::Exact(bytes) => match String::from_utf8(bytes) {
            Ok(text) => CaptureConstancy::ConstantText(text.into_boxed_str()),
            Err(_) => CaptureConstancy::ConstantOpaque,
        },
    }
}

/// Validate all regex and glob literals inside one `MatchValue`.
fn validate_match_value_regexes(val: &MatchValue) -> Result<(), ComparePlanError> {
    let mut stack = vec![val];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::CountMatches(inner, pattern)
            | MatchValue::DistinctMatches(inner, pattern) => {
                validate_byte_regex(pattern.as_ref())?;
                stack.push(inner);
            }
            MatchValue::Tuple(items) => {
                stack.extend(items.iter().rev());
            }
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner)
            | MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner)) => stack.push(inner),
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
            | MatchValue::Maximum(
                Series::Start(_)
                | Series::Column(..)
                | Series::Difference(..)
                | Series::PriorMax(..),
            )
            | MatchValue::DistinctCount(
                Series::Start(_)
                | Series::Column(..)
                | Series::Difference(..)
                | Series::PriorMax(..),
            ) => {}
        }
    }
    Ok(())
}

/// Validate regex and glob literals inside one `MatchCondition`.
fn validate_match_condition_regexes(cond: &MatchCondition) -> Result<(), ComparePlanError> {
    validate_match_value_regexes(&cond.left)?;
    validate_match_value_regexes(&cond.right)?;
    match cond.comparison {
        Comparison::Matches | Comparison::Excludes => {
            if let MatchValue::Bytes(pattern) = &cond.right {
                validate_byte_regex(pattern.as_ref())?;
            }
        }
        Comparison::Glob | Comparison::NotGlob => match &cond.right {
            MatchValue::Bytes(glob) => validate_glob_pattern(glob.as_ref())?,
            MatchValue::ByteSet(globs) => validate_glob_set(globs)?,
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
            | MatchValue::Subtract(..) => {}
        },
        Comparison::Equal
        | Comparison::Unequal
        | Comparison::Less
        | Comparison::AtMost
        | Comparison::Greater
        | Comparison::AtLeast
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith => {}
    }
    Ok(())
}

/// Validate regex literals inside one `StructuralTest`.
fn validate_structural_test_regex(test: &StructuralTest) -> Result<(), ComparePlanError> {
    match test {
        StructuralTest::Matches(pattern)
        | StructuralTest::Excludes(pattern)
        | StructuralTest::Capture(pattern)
        | StructuralTest::Fact {
            comparison: Comparison::Matches | Comparison::Excludes,
            value: StructuralFactValue::Bytes(pattern),
            ..
        } => {
            validate_byte_regex(pattern.as_ref())?;
        }
        StructuralTest::Fact {
            comparison: Comparison::Glob | Comparison::NotGlob,
            value,
            ..
        } => match value {
            StructuralFactValue::Bytes(glob) => validate_glob_pattern(glob.as_ref())?,
            StructuralFactValue::ByteSet(globs) => validate_glob_set(globs)?,
            StructuralFactValue::Number(_) => {}
        },
        StructuralTest::Fact { .. }
        | StructuralTest::Tag(_)
        | StructuralTest::OpSpelling(_)
        | StructuralTest::ExcludeOpSpelling(_)
        | StructuralTest::Source(_)
        | StructuralTest::SourceOneOf(_)
        | StructuralTest::ExcludeSourceOneOf(_)
        | StructuralTest::StartsWith(_)
        | StructuralTest::NotStartsWith(_)
        | StructuralTest::EndsWith(_)
        | StructuralTest::NotEndsWith(_)
        | StructuralTest::Line(_)
        | StructuralTest::LineHead
        | StructuralTest::Join { .. } => {}
    }
    Ok(())
}

/// Validate regex literals inside a slice of `StructuralTest`s.
fn validate_structural_tests_regexes(tests: &[StructuralTest]) -> Result<(), ComparePlanError> {
    for test in tests {
        validate_structural_test_regex(test)?;
    }
    Ok(())
}

/// Validate regex literals across all wrapper branches of `through`.
fn validate_through_regexes(through: &EdgePath) -> Result<(), ComparePlanError> {
    if let EdgePath::ThroughAny(branches) = through {
        for test in branches.iter().flat_map(|branch| &branch.tests) {
            validate_structural_test_regex(test)?;
        }
    }
    Ok(())
}

/// Worklist item for iterative `StructuralMatch` regex validation.
enum RegexShapeWork<'a> {
    /// Validate one structural match node and enqueue its edges.
    Shape(&'a StructuralMatch),
    /// Validate wrapper-branch tests attached to an edge.
    Through(&'a EdgePath),
}

/// Iteratively validate all regex literals inside a `StructuralMatch` tree.
fn validate_structural_match_regexes(shape: &StructuralMatch) -> Result<(), ComparePlanError> {
    let mut stack = vec![RegexShapeWork::Shape(shape)];
    while let Some(item) = stack.pop() {
        match item {
            RegexShapeWork::Through(through) => validate_through_regexes(through)?,
            RegexShapeWork::Shape(cur) => {
                validate_structural_tests_regexes(&cur.tests)?;
                stack.extend(cur.edges.iter().rev().flat_map(|edge| {
                    [
                        RegexShapeWork::Shape(&edge.target),
                        RegexShapeWork::Through(&edge.through),
                    ]
                }));
            }
        }
    }
    Ok(())
}

/// Validate every regex and glob literal inside a lowered Stage-1 `MatchClause`.
///
/// # Errors
/// Returns `ComparePlanError::InvalidRegex` if any structural test, condition, or directive regex
/// fails compilation.
pub(in crate::compare_plan) fn validate_match_clause_regexes(
    clause: &MatchClause,
) -> Result<(), ComparePlanError> {
    validate_structural_match_regexes(&clause.root)?;
    for cond in clause.conditions.iter().chain(
        clause
            .or_groups
            .iter()
            .flat_map(|group| &group.0)
            .flat_map(|branch| branch.iter()),
    ) {
        validate_match_condition_regexes(cond)?;
    }
    match &clause.suppression {
        EmissionPolicy::Comments {
            directive, entry, ..
        }
        | EmissionPolicy::AuditComments {
            directive, entry, ..
        } => {
            validate_byte_regex(directive.as_ref())?;
            validate_byte_regex(entry.as_ref())?;
        }
        EmissionPolicy::Unconditional | EmissionPolicy::Suppress(_) => {}
    }
    Ok(())
}
