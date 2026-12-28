//! Pure lexical predicate evaluation helpers (source, regex, line, fact, join, tuple-set).

use super::{LexCand, LexicalVm, StepVerdict, apply_line_affix, u32_to_usize, usize_to_u32};
use crate::direct_match::concepts::matcher::local_eval;
use crate::direct_match::concepts::matcher::types::FactInput;
use crate::direct_match::concepts::matcher::types::KeyNum;
use crate::direct_match::concepts::vm_ir::ops::{RegexCheckData, SourceCheckData, VmTupleSetCheck};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CompiledFactTest, CompiledJoinTest, JoinTarget, LineExact,
};
use crate::direct_match::schema::SourceBytes;
use crate::walk_runner::concepts::walk_pass::service::slice_span;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_tree::interface::LexicalFileServicePort;
use ryo_language::{ByteSpan, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty};

/// Read raw text bytes from a lexical span for join / tuple-set checks.
pub(super) fn read_prop_bytes(
    source: SourceBytes<'_>,
    span: ByteSpan,
    prop: MatchProperty,
) -> Result<SourceBytes<'_>, WalkError> {
    match prop {
        MatchProperty::Text => slice_span(source, span),
        MatchProperty::Fact(_)
        | MatchProperty::File
        | MatchProperty::FileLines
        | MatchProperty::FileExecutable
        | MatchProperty::FileModule
        | MatchProperty::FileReadable
        | MatchProperty::Op
        | MatchProperty::FieldIndex
        | MatchProperty::Start
        | MatchProperty::End
        | MatchProperty::Line
        | MatchProperty::EndLine
        | MatchProperty::Column => Err(WalkError::Library),
    }
}

/// Evaluate `VmOp::CheckSource` against `span`.
pub(super) fn eval_check_source(
    source: SourceBytes<'_>,
    span: ByteSpan,
    data: &SourceCheckData,
) -> Result<StepVerdict, WalkError> {
    let bytes = slice_span(source, span)?;
    for group in &data.allow {
        if local_eval::word_list_matches(group, bytes.0) == Flag::Lowered {
            return Ok(StepVerdict::Reject);
        }
    }
    if !data.exclude.is_empty()
        && local_eval::word_list_matches(&data.exclude, bytes.0) == Flag::Raised
    {
        return Ok(StepVerdict::Reject);
    }
    Ok(StepVerdict::Next)
}

/// Evaluate `VmOp::CheckRegex` against `span`.
pub(super) fn eval_check_regex(
    source: SourceBytes<'_>,
    span: ByteSpan,
    data: &RegexCheckData,
) -> Result<StepVerdict, WalkError> {
    let bytes = slice_span(source, span)?;
    if local_eval::needles_ok(&data.needles, bytes) == Flag::Lowered {
        return Ok(StepVerdict::Reject);
    }
    for regex in &data.matches {
        if local_eval::regex_is_match(regex, bytes) == Flag::Lowered {
            return Ok(StepVerdict::Reject);
        }
    }
    for regex in &data.excludes {
        if local_eval::regex_is_match(regex, bytes) == Flag::Raised {
            return Ok(StepVerdict::Reject);
        }
    }
    Ok(StepVerdict::Next)
}

/// Evaluate `VmOp::CheckFactNum` on `cand`.
pub(super) fn eval_check_fact_num<L>(
    lexical: &L,
    cand: LexCand,
    prop: SyntaxProperty,
    cmp: Comparison,
    expected: i64,
) -> Result<StepVerdict, WalkError>
where
    L: LexicalFileServicePort,
{
    let LexCand::Token { token, .. } = cand else {
        return Ok(StepVerdict::Reject);
    };
    let val = lexical.token_fact(token, prop)?;
    Ok(
        if local_eval::check_fact_num(&val, cmp, KeyNum(expected)) == Flag::Raised {
            StepVerdict::Next
        } else {
            StepVerdict::Reject
        },
    )
}

/// Evaluate `VmOp::CheckFactBytes` on `cand`.
pub(super) fn eval_check_fact_bytes<L>(
    lexical: &L,
    cand: LexCand,
    prop: SyntaxProperty,
    cmp: Comparison,
    expected: &[u8],
) -> Result<StepVerdict, WalkError>
where
    L: LexicalFileServicePort,
{
    let LexCand::Token { token, .. } = cand else {
        return Ok(StepVerdict::Reject);
    };
    let val = lexical.token_fact(token, prop)?;
    Ok(
        if local_eval::check_fact_bytes(&val, cmp, SourceBytes(expected)) == Flag::Raised {
            StepVerdict::Next
        } else {
            StepVerdict::Reject
        },
    )
}

/// Evaluate `VmOp::CheckFact` on `cand`.
pub(super) fn eval_check_fact<L>(
    lexical: &L,
    cand: LexCand,
    test: &CompiledFactTest,
) -> Result<StepVerdict, WalkError>
where
    L: LexicalFileServicePort,
{
    let LexCand::Token { token, .. } = cand else {
        return Ok(StepVerdict::Reject);
    };
    let val = lexical.token_fact(token, test.property)?;
    Ok(
        if local_eval::check_fact_test(FactInput::Value(&val), test) == Flag::Raised {
            StepVerdict::Next
        } else {
            StepVerdict::Reject
        },
    )
}

/// Evaluate `VmOp::CheckFactOr` on `cand`.
pub(super) fn eval_check_fact_or<L>(
    lexical: &L,
    cand: LexCand,
    tests: &[CompiledFactTest],
) -> Result<StepVerdict, WalkError>
where
    L: LexicalFileServicePort,
{
    let LexCand::Token { token, .. } = cand else {
        return Ok(StepVerdict::Reject);
    };
    for test in tests {
        let val = lexical.token_fact(token, test.property)?;
        if local_eval::check_fact_test(FactInput::Value(&val), test) == Flag::Raised {
            return Ok(StepVerdict::Next);
        }
    }
    Ok(StepVerdict::Reject)
}

/// Evaluate `VmOp::CheckLine` on register `reg`.
pub(super) fn eval_check_line<L>(
    vm: &mut LexicalVm<'_, '_, L>,
    reg: u8,
    line_head: AncScope,
    exact: LineExact,
) -> Result<StepVerdict, WalkError>
where
    L: LexicalFileServicePort,
{
    let cand = vm.reg(reg)?;
    if line_head == AncScope::Track {
        let start_pos = u32_to_usize(cand.span().start.0)?;
        let starts = local_eval::ensure_line_starts(vm.source, vm.line_starts);
        let line_idx = starts
            .partition_point(|&start| start.0 <= start_pos)
            .saturating_sub(1);
        let line_start = starts.get(line_idx).map_or(0, |offset| offset.0);
        let prefix = vm
            .source
            .0
            .get(line_start..start_pos)
            .ok_or(WalkError::Library)?;
        if !prefix.iter().all(|&byte| byte == b' ' || byte == b'\t') {
            return Ok(StepVerdict::Reject);
        }
    }
    if let LineExact::Exact(expected) = exact
        && vm.line_of(cand.span().start) != expected
    {
        return Ok(StepVerdict::Reject);
    }
    Ok(StepVerdict::Next)
}

/// Evaluate a two-slot lexical join predicate.
pub(super) fn eval_join<L>(
    vm: &mut LexicalVm<'_, '_, L>,
    cand: LexCand,
    test: &CompiledJoinTest,
) -> Result<Flag, WalkError>
where
    L: LexicalFileServicePort,
{
    let other_span = match test.other {
        JoinTarget::SelfCand => cand.span(),
        JoinTarget::Slot(slot) => {
            let Some(bound) = vm.bindings.iter().rev().find(|item| item.slot == slot) else {
                return Ok(Flag::Lowered);
            };
            ByteSpan {
                start: bound.start,
                end: bound.end,
            }
        }
    };
    let self_span = cand.span();
    let cmp = match (test.self_prop, test.other_prop) {
        (MatchProperty::Text, MatchProperty::Text) => {
            let lhs = local_eval::apply_join_affix(
                &test.self_affix,
                read_prop_bytes(vm.source, self_span, MatchProperty::Text)?,
            );
            let rhs = local_eval::apply_join_affix(
                &test.other_affix,
                read_prop_bytes(vm.source, other_span, MatchProperty::Text)?,
            );
            local_eval::apply_ord(test.operator, lhs.0.cmp(rhs.0))
        }
        (MatchProperty::Line, MatchProperty::Line) => {
            let lhs = i64::try_from(vm.line_of(self_span.start).0).unwrap_or(i64::MAX);
            let rhs = i64::try_from(vm.line_of(other_span.start).0).unwrap_or(i64::MAX);
            let lhs_adj = apply_line_affix(lhs, &test.self_affix);
            let rhs_adj = apply_line_affix(rhs, &test.other_affix);
            local_eval::apply_ord(test.operator, lhs_adj.cmp(&rhs_adj))
        }
        (MatchProperty::Start, MatchProperty::Start) => {
            local_eval::apply_ord(test.operator, self_span.start.cmp(&other_span.start))
        }
        (MatchProperty::End, MatchProperty::End) => {
            local_eval::apply_ord(test.operator, self_span.end.cmp(&other_span.end))
        }
        (MatchProperty::Start, MatchProperty::End) => {
            local_eval::apply_ord(test.operator, self_span.start.cmp(&other_span.end))
        }
        (MatchProperty::End, MatchProperty::Start) => {
            local_eval::apply_ord(test.operator, self_span.end.cmp(&other_span.start))
        }
        _ => return Err(WalkError::Library),
    };
    Ok(cmp)
}

/// Evaluate a tuple-set membership check over bound lexical slots.
pub(super) fn eval_tuple_set<L>(
    vm: &mut LexicalVm<'_, '_, L>,
    check: &VmTupleSetCheck,
) -> Result<Flag, WalkError>
where
    L: LexicalFileServicePort,
{
    vm.tuple_buf.clear();
    for col in &check.cols {
        let Some(bound) = vm.bindings.iter().rev().find(|item| item.slot == col.slot) else {
            return Ok(Flag::Lowered);
        };
        let span = ByteSpan {
            start: bound.start,
            end: bound.end,
        };
        let raw = read_prop_bytes(vm.source, span, col.property)?;
        let raw_len = usize_to_u32(raw.0.len())?;
        vm.tuple_buf.push(0x01_u8);
        if col.lower == Flag::Raised && !raw.0.is_ascii() {
            let Ok(text) = std::str::from_utf8(raw.0) else {
                return Err(WalkError::Library);
            };
            let lower = text.to_lowercase();
            let lower_len = usize_to_u32(lower.len())?;
            vm.tuple_buf.extend_from_slice(&lower_len.to_le_bytes());
            vm.tuple_buf.extend_from_slice(lower.as_bytes());
        } else if col.lower == Flag::Raised {
            vm.tuple_buf.extend_from_slice(&raw_len.to_le_bytes());
            vm.tuple_buf
                .extend(raw.0.iter().map(u8::to_ascii_lowercase));
        } else {
            vm.tuple_buf.extend_from_slice(&raw_len.to_le_bytes());
            vm.tuple_buf.extend_from_slice(raw.0);
        }
    }
    let present = check.set.contains(vm.tuple_buf.as_slice());
    let ok = if check.negated == Flag::Raised {
        !present
    } else {
        present
    };
    Ok(if ok { Flag::Raised } else { Flag::Lowered })
}
