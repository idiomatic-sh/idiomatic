//! Shared regex/glob validation and `regex-syntax` HIR constant-capture analysis.
//!
//! Used by both `compare_plan` logical validation and `ryo_operators` physical compilation so
//! accepted logical queries never fail physical regex/glob compilation and constant-output
//! regex captures (such as `capture(x, "^()")`) cannot pass as discriminating join keys.

pub(in crate::compare_plan) mod clause;

use super::super::errors::ComparePlanError;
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

/// Slice range into [`HirEvalStack::pool`] holding one exact byte sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PoolSpan {
    /// Start byte offset into `pool`.
    start: usize,
    /// Byte length (guaranteed `<= MAX_CONST_EXPAND_BYTES`).
    len: usize,
}

impl PoolSpan {
    /// Empty zero-length span.
    const EMPTY: Self = Self {
        start: 0_usize,
        len: 0_usize,
    };
}

/// Internal HIR evaluation lattice for constant-output analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HirConstEval {
    /// Sub-expression can produce at least two distinct byte sequences.
    Dynamic,
    /// Sub-expression has an empty language (matches no string at all).
    Unmatchable,
    /// Sub-expression matches at most one exact byte sequence stored in `pool`.
    Exact(PoolSpan),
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

/// Reusable regex source buffer translating one or more globs without per-item allocations.
struct GlobRegexBuf {
    /// Accumulated regex text.
    out: String,
}

impl GlobRegexBuf {
    /// Append one anchored glob regex (`^...$`) directly into `self.out`.
    fn push_glob(&mut self, glob: &str) {
        self.out.push('^');
        let bytes = glob.as_bytes();
        let mut pos = 0_usize;
        let mut brace_depth = 0_usize;
        while let Some(&byte) = bytes.get(pos) {
            match byte {
                b'*' => {
                    if bytes.get(pos + 1_usize) == Some(&b'*') {
                        if bytes.get(pos + 2_usize) == Some(&b'/') {
                            self.out.push_str("(?:.*/)?");
                            pos += 3_usize;
                        } else {
                            self.out.push_str(".*");
                            pos += 2_usize;
                        }
                    } else {
                        self.out.push_str("[^/]*");
                        pos += 1_usize;
                    }
                }
                b'?' => {
                    self.out.push_str("[^/]");
                    pos += 1_usize;
                }
                b'{' => {
                    brace_depth += 1_usize;
                    self.out.push_str("(?:");
                    pos += 1_usize;
                }
                b'}' if brace_depth > 0_usize => {
                    brace_depth -= 1_usize;
                    self.out.push(')');
                    pos += 1_usize;
                }
                b',' if brace_depth > 0_usize => {
                    self.out.push('|');
                    pos += 1_usize;
                }
                b'.' | b'+' | b'(' | b')' | b'|' | b'^' | b'$' | b'[' | b']' | b'\\' => {
                    self.out.push('\\');
                    self.out.push(char::from(byte));
                    pos += 1_usize;
                }
                _ => {
                    if let Some(ch) = glob.get(pos..).and_then(|rest| rest.chars().next()) {
                        self.out.push(ch);
                        pos += ch.len_utf8();
                    } else {
                        pos += 1_usize;
                    }
                }
            }
        }
        self.out.push('$');
    }
}

/// Convert a wildcard glob pattern (`*`, `**`, `?`, `{a,b}`) into an anchored regex string.
#[must_use]
pub fn glob_to_regex_source(glob: &str) -> String {
    let mut buf = GlobRegexBuf {
        out: String::with_capacity(glob.len().saturating_mul(2_usize).saturating_add(2_usize)),
    };
    buf.push_glob(glob);
    buf.out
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
    let estimated: usize = globs
        .iter()
        .map(|glob| {
            glob.as_ref()
                .len()
                .saturating_mul(2_usize)
                .saturating_add(3_usize)
        })
        .sum();
    let mut buf = GlobRegexBuf {
        out: String::with_capacity(estimated.saturating_add(4_usize)),
    };
    buf.out.push_str("(?:");
    for (idx, glob) in globs.iter().enumerate() {
        if idx > 0 {
            buf.out.push('|');
        }
        buf.push_glob(glob.as_ref());
    }
    buf.out.push(')');
    if let Err(err) = TextRegex::new(buf.out.as_str()) {
        drop(err);
        return Err(ComparePlanError::InvalidRegex(WordText::from(
            buf.out.as_str(),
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

/// Cohesive evaluation stack and shared byte pool for iterative post-order HIR constancy analysis.
struct HirEvalStack {
    /// Evaluated operand stack.
    values: Vec<HirConstEval>,
    /// Shared byte arena storing exact constant byte sequences without per-node allocations.
    pool: Vec<u8>,
}

impl HirEvalStack {
    /// Borrow the byte slice referenced by `span`.
    fn span_bytes(&self, span: PoolSpan) -> &[u8] {
        let end = span.start.saturating_add(span.len);
        let Some(slice) = self.pool.get(span.start..end) else {
            return &[];
        };
        slice
    }

    /// Push `bytes` into `self.pool` when within `MAX_CONST_EXPAND_BYTES`.
    fn intern_bytes(&mut self, bytes: &[u8]) -> HirConstEval {
        if bytes.is_empty() {
            return HirConstEval::Exact(PoolSpan::EMPTY);
        }
        if bytes.len() > MAX_CONST_EXPAND_BYTES {
            return HirConstEval::FixedOversized;
        }
        let start = self.pool.len();
        self.pool.extend_from_slice(bytes);
        HirConstEval::Exact(PoolSpan {
            start,
            len: bytes.len(),
        })
    }

    /// Evaluate a leaf HIR node (`Empty`, `Look`, `Literal`, or `Class`) into `self.values`.
    fn eval_leaf(&mut self, hir: &Hir) {
        let eval = match hir.kind() {
            HirKind::Empty | HirKind::Look(_) => HirConstEval::Exact(PoolSpan::EMPTY),
            HirKind::Literal(lit) => self.intern_bytes(&lit.0),
            HirKind::Class(Class::Unicode(unicode)) => {
                let ranges = unicode.ranges();
                let Some(only) = ranges.first() else {
                    self.values.push(HirConstEval::Unmatchable);
                    return;
                };
                if ranges.len() == 1_usize && only.start() == only.end() {
                    let mut utf8 = [0_u8; 4];
                    let encoded = only.start().encode_utf8(&mut utf8);
                    self.intern_bytes(encoded.as_bytes())
                } else {
                    HirConstEval::Dynamic
                }
            }
            HirKind::Class(Class::Bytes(bytes)) => {
                let ranges = bytes.ranges();
                let Some(only) = ranges.first() else {
                    self.values.push(HirConstEval::Unmatchable);
                    return;
                };
                if ranges.len() == 1_usize && only.start() == only.end() {
                    self.intern_bytes(&[only.start()])
                } else {
                    HirConstEval::Dynamic
                }
            }
            HirKind::Capture(_)
            | HirKind::Concat(_)
            | HirKind::Alternation(_)
            | HirKind::Repetition(_) => HirConstEval::Dynamic,
        };
        self.values.push(eval);
    }

    /// Combine constant-output results across a `HirKind::Concat` sequence.
    fn combine_concat(&mut self, count: usize) {
        let start = self.values.len().saturating_sub(count);
        let pool_start = self.pool.len();
        let mut total_len = 0_usize;
        let mut saw_unmatchable = 0_u8;
        let mut saw_dynamic = 0_u8;
        let mut saw_oversized = 0_u8;
        for item in self.values.drain(start..) {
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
                HirConstEval::Exact(span) => {
                    if saw_unmatchable == 0_u8 && saw_dynamic == 0_u8 && saw_oversized == 0_u8 {
                        let next_len = total_len.saturating_add(span.len);
                        if next_len > MAX_CONST_EXPAND_BYTES {
                            saw_oversized = 1_u8;
                        } else if span.len > 0_usize {
                            let end = span.start.saturating_add(span.len);
                            self.pool.extend_from_within(span.start..end);
                            total_len = next_len;
                        } else {
                            // Empty span contributes zero bytes.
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
        } else if total_len == 0_usize {
            HirConstEval::Exact(PoolSpan::EMPTY)
        } else {
            HirConstEval::Exact(PoolSpan {
                start: pool_start,
                len: total_len,
            })
        };
        self.values.push(combined);
    }

    /// Combine constant-output results across a `HirKind::Alternation` branch list.
    fn combine_alternation(&mut self, count: usize) {
        let start = self.values.len().saturating_sub(count);
        let mut chosen = HirConstEval::Unmatchable;
        for item in self.values.drain(start..) {
            if chosen == HirConstEval::Dynamic {
                continue;
            }
            match item {
                HirConstEval::Unmatchable => {}
                HirConstEval::Dynamic | HirConstEval::FixedOversized => {
                    chosen = HirConstEval::Dynamic;
                }
                HirConstEval::Exact(span) => match chosen {
                    HirConstEval::Unmatchable => {
                        chosen = HirConstEval::Exact(span);
                    }
                    HirConstEval::Exact(prev)
                        if self
                            .pool
                            .get(prev.start..prev.start.saturating_add(prev.len))
                            == self
                                .pool
                                .get(span.start..span.start.saturating_add(span.len)) => {}
                    HirConstEval::Exact(_)
                    | HirConstEval::Dynamic
                    | HirConstEval::FixedOversized => {
                        chosen = HirConstEval::Dynamic;
                    }
                },
            }
        }
        self.values.push(chosen);
    }

    /// Combine constant-output behavior of a `HirKind::Repetition` node with its evaluated body.
    fn combine_repetition(&mut self, rep: &regex_syntax::hir::Repetition) {
        let Some(sub_val) = self.values.pop() else {
            return;
        };
        let combined = match sub_val {
            HirConstEval::Unmatchable => {
                if rep.min == 0_u32 {
                    HirConstEval::Exact(PoolSpan::EMPTY)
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
            HirConstEval::Exact(span) => {
                if span.len == 0_usize {
                    HirConstEval::Exact(PoolSpan::EMPTY)
                } else if rep.max != Some(rep.min) {
                    HirConstEval::Dynamic
                } else if let Ok(count) = usize::try_from(rep.min) {
                    let expanded_len = span.len.saturating_mul(count);
                    if expanded_len > MAX_CONST_EXPAND_BYTES {
                        HirConstEval::FixedOversized
                    } else {
                        let pool_start = self.pool.len();
                        let src_end = span.start.saturating_add(span.len);
                        for _ in 0_usize..count {
                            self.pool.extend_from_within(span.start..src_end);
                        }
                        HirConstEval::Exact(PoolSpan {
                            start: pool_start,
                            len: expanded_len,
                        })
                    }
                } else {
                    HirConstEval::FixedOversized
                }
            }
        };
        self.values.push(combined);
    }
}

/// Evaluate whether `hir` can match at most one fixed byte string across all inputs.
fn eval_hir_const(hir: &Hir) -> CaptureConstancy {
    let mut work = vec![HirEvalWork::Visit(hir)];
    let mut eval = HirEvalStack {
        values: Vec::with_capacity(8),
        pool: Vec::with_capacity(64),
    };
    while let Some(step) = work.pop() {
        match step {
            HirEvalWork::Visit(cur) => match cur.kind() {
                HirKind::Empty | HirKind::Look(_) | HirKind::Literal(_) | HirKind::Class(_) => {
                    eval.eval_leaf(cur);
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
                        eval.values.push(HirConstEval::Exact(PoolSpan::EMPTY));
                    } else {
                        work.push(HirEvalWork::FinishRepetition(rep));
                        work.push(HirEvalWork::Visit(&rep.sub));
                    }
                }
            },
            HirEvalWork::FinishConcat(count) => eval.combine_concat(count),
            HirEvalWork::FinishAlternation(count) => eval.combine_alternation(count),
            HirEvalWork::FinishRepetition(rep) => eval.combine_repetition(rep),
        }
    }
    match eval.values.pop().unwrap_or(HirConstEval::Dynamic) {
        HirConstEval::Dynamic => CaptureConstancy::Dynamic,
        HirConstEval::Unmatchable | HirConstEval::FixedOversized => {
            CaptureConstancy::ConstantOpaque
        }
        HirConstEval::Exact(span) => match std::str::from_utf8(eval.span_bytes(span)) {
            Ok(text) => CaptureConstancy::ConstantText(Box::from(text)),
            Err(_) => CaptureConstancy::ConstantOpaque,
        },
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
    eval_hir_const(target)
}
