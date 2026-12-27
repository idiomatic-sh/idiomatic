//! YAML 1.2 token dispatch, whitespace/comment skipping, and structural indicator scanning.

use crate::scanner::{
    YamlDocumentRegion, YamlInsertAtToken, YamlLineLead, YamlScanFailure, YamlScanner,
    YamlSimpleKeyAllowance, YamlStreamPhase, inactive_simple_key, make_synthesized, make_token,
};
use crate::scanner_chars::{
    YamlByteClass, YamlMatch, col_lt_indent, is_alpha, is_blank, is_blank_or_breakz, is_break,
    is_breakz, is_flow, offset_starts_at_col0,
};
use crate::scanner_scalars::{self, YamlBlockScalarStyle, YamlQuotedKind};
use crate::types::{
    YamlCommentSpan, YamlFlowState, YamlIndentLevel, YamlLineSpanKind, YamlScanTokenKind,
    YamlSimpleKeyState,
};
use ryo_parser::checked_offset;

/// Whether `skip_ws_to_eol` consumes tabs alongside spaces.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlTabPolicy {
    /// Consume spaces and tabs.
    SkipTabs,
    /// Consume spaces only (leave tabs for caller).
    SpacesOnly,
}

/// Whether a whitespace character kind appeared before end of line.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlSpacePresence {
    /// None observed.
    Absent,
    /// At least one observed.
    Present,
}

/// Summary of whitespace skipped up to the end of a line.
#[derive(Clone, Copy)]
pub(crate) struct YamlEolWhitespace {
    /// Whether at least one `\t` was skipped.
    pub(crate) found_tabs: YamlSpacePresence,
    /// Whether at least one `' '` was skipped.
    pub(crate) has_yaml_ws: YamlSpacePresence,
}

/// Whether a scanned anchor/alias indicator is `&` or `*`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlAnchorOrAlias {
    /// Anchor definition `&name`.
    Anchor,
    /// Alias reference `*name`.
    Alias,
}

/// Whether `skip_to_next_token` has encountered an indentation tab inside a block collection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlIndentTab {
    /// Normal scanning state.
    Clean,
    /// Consumed a tab before column reached active indent; only blanks/comments/breaks may follow.
    SawTab,
}

/// Whether mandatory YAML whitespace after `?` has been satisfied.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlSpaceRequirement {
    /// Mandatory whitespace not yet seen.
    Needed,
    /// At least one space or line break was consumed.
    Satisfied,
}

/// Whether `:` inside a flow sequence opened an implicit single-pair flow mapping (`[k: v]`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlImplicitFlowMap {
    /// Ordinary block or explicit flow mapping.
    Ordinary,
    /// Implicit mapping entry inside a flow sequence.
    ImplicitInSequence,
}

/// Record a `#` comment up to (excluding) the line break.
pub(crate) fn eat_comment(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    let start = scanner.pos;
    scanner.bump_class(YamlByteClass::NonBreak);
    let Ok(start_off) = checked_offset(start) else {
        return Err(YamlScanFailure::Overflow { byte_len: start });
    };
    let Ok(end_off) = checked_offset(scanner.pos) else {
        return Err(YamlScanFailure::Overflow {
            byte_len: scanner.pos,
        });
    };
    scanner.buf.comment_spans.push(YamlCommentSpan {
        start: start_off,
        end: end_off,
    });
    Ok(())
}

/// Skip spaces (and optionally tabs) and trailing comments up to the end of line.
#[inline]
pub(crate) fn skip_ws_to_eol_only(
    scanner: &mut YamlScanner<'_, '_>,
    tab_policy: YamlTabPolicy,
) -> Result<(), YamlScanFailure> {
    let YamlEolWhitespace { .. } = skip_ws_to_eol(scanner, tab_policy)?;
    Ok(())
}

/// Skip spaces (and optionally tabs) and trailing comments up to the end of line, returning summary.
pub(crate) fn skip_ws_to_eol(
    scanner: &mut YamlScanner<'_, '_>,
    tab_policy: YamlTabPolicy,
) -> Result<YamlEolWhitespace, YamlScanFailure> {
    let mut found_tabs = YamlSpacePresence::Absent;
    let mut has_yaml_ws = YamlSpacePresence::Absent;
    loop {
        match scanner.peek() {
            b' ' => {
                has_yaml_ws = YamlSpacePresence::Present;
                scanner.bump_space_run();
            }
            b'\t' if tab_policy == YamlTabPolicy::SkipTabs => {
                found_tabs = YamlSpacePresence::Present;
                scanner.bump_blank();
            }
            b'#' if found_tabs == YamlSpacePresence::Absent
                && has_yaml_ws == YamlSpacePresence::Absent
                && scanner.col != 0_usize =>
            {
                return Err(scanner.syntax_error(scanner.pos));
            }
            b'#' => eat_comment(scanner)?,
            _ => break,
        }
    }
    Ok(YamlEolWhitespace {
        found_tabs,
        has_yaml_ws,
    })
}

/// Skip YAML whitespace, comments, BOMs outside documents, and line breaks until the next token.
pub(crate) fn skip_to_next_token(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    let mut tab_state = YamlIndentTab::Clean;
    loop {
        if tab_state == YamlIndentTab::SawTab {
            match scanner.peek() {
                b' ' => scanner.bump_space_run(),
                b'\t' => scanner.bump_blank(),
                b'#' => {
                    eat_comment(scanner)?;
                    tab_state = YamlIndentTab::Clean;
                }
                b'\n' | b'\r' => {
                    scanner.bump_break_in_stream();
                    tab_state = YamlIndentTab::Clean;
                }
                byte if is_breakz(byte) == YamlMatch::Matched => break,
                _ => return Err(scanner.syntax_error(scanner.pos)),
            }
            continue;
        }
        match scanner.peek() {
            b'\t'
                if scanner.is_within_block() == YamlMatch::Matched
                    && scanner.leading_whitespace == YamlLineLead::WhitespaceOnly
                    && col_lt_indent(scanner.col, scanner.indent) == YamlMatch::Matched =>
            {
                scanner.bump_blank();
                tab_state = YamlIndentTab::SawTab;
            }
            b' ' => scanner.bump_space_run(),
            b'\t' => scanner.bump_blank(),
            b'\n' | b'\r' => scanner.bump_break_in_stream(),
            b'#' => eat_comment(scanner)?,
            0xEF_u8
                if scanner.in_document == YamlDocumentRegion::Outside
                    && scanner.next_is_bom() == YamlMatch::Matched =>
            {
                scanner.bump_bom();
            }
            _ => break,
        }
    }
    Ok(())
}

/// Skip mandatory YAML whitespace (` `, line breaks, comments) after `?`.
pub(crate) fn skip_yaml_whitespace(
    scanner: &mut YamlScanner<'_, '_>,
) -> Result<(), YamlScanFailure> {
    let mut need_whitespace = YamlSpaceRequirement::Needed;
    loop {
        match scanner.peek() {
            b' ' => {
                scanner.bump_blank();
                need_whitespace = YamlSpaceRequirement::Satisfied;
            }
            b'\n' | b'\r' => {
                scanner.bump_break_in_stream();
                need_whitespace = YamlSpaceRequirement::Satisfied;
            }
            b'#' => eat_comment(scanner)?,
            _ => break,
        }
    }
    if need_whitespace == YamlSpaceRequirement::Needed {
        Err(scanner.syntax_error(scanner.pos))
    } else {
        Ok(())
    }
}

/// Scan and enqueue at least one next YAML 1.2 token.
pub(crate) fn fetch_next_token(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    if scanner.stream_phase == YamlStreamPhase::Pending {
        return fetch_stream_start(scanner);
    }
    skip_to_next_token(scanner)?;
    scanner.stale_simple_keys()?;
    scanner.unroll_indent(YamlIndentLevel::Col(scanner.col))?;

    if scanner.is_eof() == YamlMatch::Matched {
        return fetch_stream_end(scanner);
    }

    if scanner.col == 0_usize {
        if scanner.peek() == b'%' {
            return fetch_directive(scanner);
        }
        if scanner.next_is_document_start() == YamlMatch::Matched {
            scanner.in_document = YamlDocumentRegion::Inside;
            return fetch_document_indicator(scanner, YamlScanTokenKind::DocumentStart);
        }
        if scanner.next_is_document_end() == YamlMatch::Matched {
            scanner.in_document = YamlDocumentRegion::Outside;
            fetch_document_indicator(scanner, YamlScanTokenKind::DocumentEnd)?;
            skip_ws_to_eol_only(scanner, YamlTabPolicy::SkipTabs)?;
            if is_breakz(scanner.peek()) == YamlMatch::Unmatched {
                return Err(scanner.syntax_error(scanner.pos));
            }
            return Ok(());
        }
    }

    if col_lt_indent(scanner.col, scanner.indent) == YamlMatch::Matched {
        return Err(scanner.syntax_error(scanner.pos));
    }

    scanner.in_document = YamlDocumentRegion::Inside;
    let cur = scanner.peek();
    let next = scanner.peek_nth(1_usize);
    match cur {
        b'[' => fetch_flow_collection_start(scanner, YamlScanTokenKind::FlowSequenceStart),
        b'{' => fetch_flow_collection_start(scanner, YamlScanTokenKind::FlowMappingStart),
        b']' => fetch_flow_collection_end(scanner, YamlScanTokenKind::FlowSequenceEnd),
        b'}' => fetch_flow_collection_end(scanner, YamlScanTokenKind::FlowMappingEnd),
        b',' => fetch_flow_entry(scanner),
        b'-' if is_blank_or_breakz(next) == YamlMatch::Matched => fetch_block_entry(scanner),
        b'?' if is_blank_or_breakz(next) == YamlMatch::Matched => fetch_key(scanner),
        b':' if is_blank_or_breakz(next) == YamlMatch::Matched => fetch_value(scanner),
        b':' if scanner.flow_level > 0_usize
            && (is_flow(next) == YamlMatch::Matched
                || scanner.pos == scanner.adjacent_value_allowed_at) =>
        {
            fetch_flow_value(scanner)
        }
        b'*' => fetch_anchor_or_alias(scanner, YamlAnchorOrAlias::Alias),
        b'&' => fetch_anchor_or_alias(scanner, YamlAnchorOrAlias::Anchor),
        b'!' => fetch_tag(scanner),
        b'|' if scanner.flow_level == 0_usize => {
            scanner_scalars::fetch_block_scalar(scanner, YamlBlockScalarStyle::Literal)
        }
        b'>' if scanner.flow_level == 0_usize => {
            scanner_scalars::fetch_block_scalar(scanner, YamlBlockScalarStyle::Folded)
        }
        b'\'' => scanner_scalars::fetch_flow_scalar(scanner, YamlQuotedKind::Single),
        b'"' => scanner_scalars::fetch_flow_scalar(scanner, YamlQuotedKind::Double),
        b'%' | b'@' | b'`' => Err(scanner.syntax_error(scanner.pos)),
        _ => scanner_scalars::fetch_plain_scalar(scanner),
    }
}

/// Emit initial `StreamStart` token and initialize level-0 simple-key slot.
pub(crate) fn fetch_stream_start(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    scanner.indent = YamlIndentLevel::Root;
    scanner.stream_phase = YamlStreamPhase::Running;
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Allowed;
    let tok = make_synthesized(YamlScanTokenKind::StreamStart, 0_usize)?;
    scanner.buf.tokens.push_back(tok);
    scanner.buf.simple_keys.push(inactive_simple_key());
    Ok(())
}

/// Finalize any pending simple keys, unroll all block indents, and emit `StreamEnd`.
pub(crate) fn fetch_stream_end(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    while let Some(level) = scanner.buf.active_simple_keys.pop() {
        if let Some(slot) = scanner.buf.simple_keys.get_mut(level) {
            if slot.state == YamlSimpleKeyState::Required {
                let err_pos = slot.pos;
                return Err(scanner.syntax_error(err_pos));
            }
            slot.state = YamlSimpleKeyState::Inactive;
        }
    }
    scanner.unroll_indent(YamlIndentLevel::Root)?;
    scanner.remove_simple_key()?;
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Forbidden;
    let tok = make_synthesized(YamlScanTokenKind::StreamEnd, scanner.pos)?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan a `%NAME ...` directive line up to any blank-preceded `#` comment or line break.
pub(crate) fn fetch_directive(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    scanner.unroll_indent(YamlIndentLevel::Root)?;
    scanner.remove_simple_key()?;
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Forbidden;

    let start = scanner.pos;
    let mut end = scanner.pos;
    loop {
        let byte = scanner.peek();
        if is_breakz(byte) == YamlMatch::Matched {
            break;
        }
        let prev_is_blank = if scanner.pos > start
            && let Some(&prev) = scanner.src.get(scanner.pos.saturating_sub(1_usize))
        {
            is_blank(prev)
        } else {
            YamlMatch::Unmatched
        };
        if byte == b'#' && prev_is_blank == YamlMatch::Matched {
            eat_comment(scanner)?;
            break;
        }
        if is_blank(byte) == YamlMatch::Matched {
            scanner.bump_blank();
        } else {
            scanner.bump_class(YamlByteClass::NonBlankOrBreak);
            end = scanner.pos;
        }
    }
    let tok = make_token(
        YamlScanTokenKind::Directive,
        start,
        end,
        YamlLineSpanKind::SingleLine,
    )?;
    scanner.buf.tokens.push_back(tok);
    if is_break(scanner.peek()) == YamlMatch::Matched {
        scanner.bump_break();
    }
    Ok(())
}

/// Scan a 3-byte `---` or `...` document indicator at column 0.
pub(crate) fn fetch_document_indicator(
    scanner: &mut YamlScanner<'_, '_>,
    kind: YamlScanTokenKind,
) -> Result<(), YamlScanFailure> {
    scanner.unroll_indent(YamlIndentLevel::Root)?;
    scanner.remove_simple_key()?;
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Forbidden;

    let start = scanner.pos;
    scanner.pos = scanner.pos.saturating_add(3_usize);
    scanner.col = scanner.col.saturating_add(3_usize);
    scanner.leading_whitespace = YamlLineLead::HasContent;
    let tok = make_token(kind, start, scanner.pos, YamlLineSpanKind::SingleLine)?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan `[` or `{` opening a flow collection.
pub(crate) fn fetch_flow_collection_start(
    scanner: &mut YamlScanner<'_, '_>,
    kind: YamlScanTokenKind,
) -> Result<(), YamlScanFailure> {
    scanner.save_simple_key();
    scanner.roll_one_col_indent();
    scanner.increase_flow_level()?;
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Allowed;

    let start = scanner.pos;
    scanner.bump();
    let token_end = scanner.pos;
    scanner
        .buf
        .flow_states
        .push(if kind == YamlScanTokenKind::FlowMappingStart {
            YamlFlowState::Mapping
        } else {
            YamlFlowState::Sequence
        });
    skip_ws_to_eol_only(scanner, YamlTabPolicy::SkipTabs)?;
    let tok = make_token(kind, start, token_end, YamlLineSpanKind::SingleLine)?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan `]` or `}` closing a flow collection.
pub(crate) fn fetch_flow_collection_end(
    scanner: &mut YamlScanner<'_, '_>,
    kind: YamlScanTokenKind,
) -> Result<(), YamlScanFailure> {
    let Some(state) = scanner.buf.flow_states.pop() else {
        return Err(scanner.syntax_error(scanner.pos));
    };
    if !matches!(
        (kind, state),
        (YamlScanTokenKind::FlowMappingEnd, YamlFlowState::Mapping)
            | (
                YamlScanTokenKind::FlowSequenceEnd,
                YamlFlowState::Sequence | YamlFlowState::ImplicitPair | YamlFlowState::ExplicitPair,
            )
    ) {
        return Err(scanner.syntax_error(scanner.pos));
    }

    scanner.remove_simple_key()?;
    scanner.decrease_flow_level();
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Forbidden;

    if state == YamlFlowState::ImplicitPair {
        let close_map = make_synthesized(YamlScanTokenKind::FlowMappingEnd, scanner.pos)?;
        scanner.buf.tokens.push_back(close_map);
    }

    let start = scanner.pos;
    scanner.bump();
    let token_end = scanner.pos;
    skip_ws_to_eol_only(scanner, YamlTabPolicy::SkipTabs)?;

    if scanner.flow_level > 0_usize {
        skip_to_next_token(scanner)?;
        scanner.adjacent_value_allowed_at = scanner.pos;
    }

    let tok = make_token(kind, start, token_end, YamlLineSpanKind::SingleLine)?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan `,` separating flow collection entries.
pub(crate) fn fetch_flow_entry(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    if scanner.flow_level == 0_usize {
        return Err(scanner.syntax_error(scanner.pos));
    }
    scanner.remove_simple_key()?;
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Allowed;

    if let Some(state @ (YamlFlowState::ImplicitPair | YamlFlowState::ExplicitPair)) =
        scanner.buf.flow_states.last_mut()
    {
        let prev_state = *state;
        *state = YamlFlowState::Sequence;
        if prev_state == YamlFlowState::ImplicitPair {
            let close_map = make_synthesized(YamlScanTokenKind::FlowMappingEnd, scanner.pos)?;
            scanner.buf.tokens.push_back(close_map);
        }
    }

    let start = scanner.pos;
    scanner.bump();
    let token_end = scanner.pos;
    skip_ws_to_eol_only(scanner, YamlTabPolicy::SkipTabs)?;
    let tok = make_token(
        YamlScanTokenKind::FlowEntry,
        start,
        token_end,
        YamlLineSpanKind::SingleLine,
    )?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan `-` starting a block sequence entry.
pub(crate) fn fetch_block_entry(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    if scanner.flow_level > 0_usize
        || scanner.simple_key_allowed == YamlSimpleKeyAllowance::Forbidden
    {
        return Err(scanner.syntax_error(scanner.pos));
    }
    if let Some(prev) = scanner.buf.tokens.back()
        && matches!(
            prev.kind,
            YamlScanTokenKind::Anchor | YamlScanTokenKind::Tag
        )
        && scanner.col == 0_usize
        && scanner.indent != YamlIndentLevel::Root
        && offset_starts_at_col0(scanner.src, prev.start) == YamlMatch::Matched
    {
        return Err(YamlScanner::syntax_error_span(prev.start, prev.end));
    }

    let start = scanner.pos;
    let col = scanner.col;
    scanner.bump();

    scanner.roll_indent(
        col,
        YamlInsertAtToken::Back,
        YamlScanTokenKind::BlockSequenceStart,
        start,
    )?;
    let ws = skip_ws_to_eol(scanner, YamlTabPolicy::SkipTabs)?;
    if ws.found_tabs == YamlSpacePresence::Present
        && scanner.peek() == b'-'
        && is_blank_or_breakz(scanner.peek_nth(1_usize)) == YamlMatch::Matched
    {
        return Err(scanner.syntax_error(scanner.pos));
    }
    skip_ws_to_eol_only(scanner, YamlTabPolicy::SpacesOnly)?;
    if is_break(scanner.peek()) == YamlMatch::Matched
        || is_flow(scanner.peek()) == YamlMatch::Matched
    {
        scanner.roll_one_col_indent();
    }
    scanner.remove_simple_key()?;
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Allowed;
    let tok = make_token(
        YamlScanTokenKind::BlockEntry,
        start,
        start.saturating_add(1_usize),
        YamlLineSpanKind::SingleLine,
    )?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan `?` starting an explicit mapping key.
pub(crate) fn fetch_key(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    let start = scanner.pos;
    if scanner.flow_level == 0_usize {
        if scanner.simple_key_allowed == YamlSimpleKeyAllowance::Forbidden {
            return Err(scanner.syntax_error(scanner.pos));
        }
        scanner.roll_indent(
            scanner.col,
            YamlInsertAtToken::Back,
            YamlScanTokenKind::BlockMappingStart,
            start,
        )?;
    } else if let Some(state @ YamlFlowState::Sequence) = scanner.buf.flow_states.last_mut() {
        *state = YamlFlowState::ExplicitPair;
    } else {
        // Explicit key inside an existing flow mapping or active pair.
    }

    scanner.remove_simple_key()?;
    scanner.simple_key_allowed = if scanner.flow_level == 0_usize {
        YamlSimpleKeyAllowance::Allowed
    } else {
        YamlSimpleKeyAllowance::Forbidden
    };
    scanner.bump();
    let token_end = scanner.pos;
    skip_yaml_whitespace(scanner)?;
    if scanner.peek() == b'\t' {
        return Err(scanner.syntax_error(scanner.pos));
    }
    let tok = make_token(
        YamlScanTokenKind::Key,
        start,
        token_end,
        YamlLineSpanKind::SingleLine,
    )?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan `:` inside a flow context when not followed by whitespace.
pub(crate) fn fetch_flow_value(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    let next = scanner.peek_nth(1_usize);
    if scanner.pos != scanner.adjacent_value_allowed_at && matches!(next, b'[' | b'{') {
        return Err(scanner.syntax_error(scanner.pos));
    }
    fetch_value(scanner)
}

/// Scan `:` mapping value indicator and retroactively synthesize `Key` / `BlockMappingStart` / `FlowMappingStart`.
pub(crate) fn fetch_value(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    let Some(&sk) = scanner.buf.simple_keys.last() else {
        return Err(scanner.syntax_error(scanner.pos));
    };
    let start = scanner.pos;
    let start_col = scanner.col;
    let implicit_flow =
        if let Some(state @ YamlFlowState::Sequence) = scanner.buf.flow_states.last_mut() {
            *state = YamlFlowState::ImplicitPair;
            YamlImplicitFlowMap::ImplicitInSequence
        } else {
            YamlImplicitFlowMap::Ordinary
        };

    scanner.bump();
    if scanner.peek() == b'\t' {
        let ws = skip_ws_to_eol(scanner, YamlTabPolicy::SkipTabs)?;
        if ws.has_yaml_ws == YamlSpacePresence::Absent
            && (scanner.peek() == b'-' || is_alpha(scanner.peek()) == YamlMatch::Matched)
        {
            return Err(scanner.syntax_error(scanner.pos));
        }
    }

    if sk.state == YamlSimpleKeyState::Inactive {
        if implicit_flow == YamlImplicitFlowMap::ImplicitInSequence {
            let flow_map = make_synthesized(YamlScanTokenKind::FlowMappingStart, start)?;
            scanner.buf.tokens.push_back(flow_map);
        }
        if scanner.flow_level == 0_usize {
            if scanner.simple_key_allowed == YamlSimpleKeyAllowance::Forbidden {
                return Err(scanner.syntax_error(start));
            }
            scanner.roll_indent(
                start_col,
                YamlInsertAtToken::Back,
                YamlScanTokenKind::BlockMappingStart,
                start,
            )?;
        }
        scanner.roll_one_col_indent();
        scanner.simple_key_allowed = if scanner.flow_level == 0_usize {
            YamlSimpleKeyAllowance::Allowed
        } else {
            YamlSimpleKeyAllowance::Forbidden
        };
    } else {
        let insert_idx = sk.token_number.saturating_sub(scanner.tokens_parsed);
        let key_tok = make_synthesized(YamlScanTokenKind::Key, sk.pos)?;
        scanner.insert_token(insert_idx, key_tok);
        if implicit_flow == YamlImplicitFlowMap::ImplicitInSequence {
            if sk.line < scanner.line {
                return Err(scanner.syntax_error(start));
            }
            let flow_map = make_synthesized(YamlScanTokenKind::FlowMappingStart, sk.pos)?;
            scanner.insert_token(insert_idx, flow_map);
        }
        scanner.roll_indent(
            sk.col,
            YamlInsertAtToken::At(sk.token_number),
            YamlScanTokenKind::BlockMappingStart,
            sk.pos,
        )?;
        scanner.roll_one_col_indent();
        scanner.consume_top_simple_key();
        scanner.simple_key_allowed = YamlSimpleKeyAllowance::Forbidden;
    }

    let val_tok = make_token(
        YamlScanTokenKind::Value,
        start,
        start.saturating_add(1_usize),
        YamlLineSpanKind::SingleLine,
    )?;
    scanner.buf.tokens.push_back(val_tok);
    Ok(())
}

/// Scan `&anchor` or `*alias`.
pub(crate) fn fetch_anchor_or_alias(
    scanner: &mut YamlScanner<'_, '_>,
    which: YamlAnchorOrAlias,
) -> Result<(), YamlScanFailure> {
    scanner.save_simple_key();
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Forbidden;

    let start = scanner.pos;
    scanner.bump();
    scanner.bump_class(YamlByteClass::AnchorChar);
    if scanner.pos == start.saturating_add(1_usize) {
        return Err(scanner.syntax_error(start));
    }
    let kind = match which {
        YamlAnchorOrAlias::Anchor => YamlScanTokenKind::Anchor,
        YamlAnchorOrAlias::Alias => YamlScanTokenKind::Alias,
    };
    let tok = make_token(kind, start, scanner.pos, YamlLineSpanKind::SingleLine)?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan `!tag`, `!!str`, `!handle!suffix`, or verbatim `!<uri>`.
pub(crate) fn fetch_tag(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    scanner.save_simple_key();
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Forbidden;

    let start = scanner.pos;
    if scanner.peek_nth(1_usize) == b'<' {
        scanner.bump();
        scanner.bump();
        scanner.bump_class(YamlByteClass::UriChar);
        if scanner.peek() != b'>' {
            return Err(scanner.syntax_error(start));
        }
        scanner.bump();
    } else {
        scanner.bump();
        scanner.bump_class(YamlByteClass::Alpha);
        if scanner.peek() == b'!' {
            scanner.bump();
        }
        scanner.bump_class(YamlByteClass::TagChar);
    }

    let next = scanner.peek();
    if is_blank_or_breakz(next) == YamlMatch::Unmatched
        && !(scanner.flow_level > 0_usize && is_flow(next) == YamlMatch::Matched)
    {
        return Err(scanner.syntax_error(start));
    }
    let tok = make_token(
        YamlScanTokenKind::Tag,
        start,
        scanner.pos,
        YamlLineSpanKind::SingleLine,
    )?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}
