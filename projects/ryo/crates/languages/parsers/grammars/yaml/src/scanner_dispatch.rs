//! YAML 1.2 token polling, dispatch, and structural indicator scanning.

use crate::scanner::{self, YamlScanner};
use crate::scanner_chars::{self, YamlByteClass, YamlMatch};
use crate::scanner_scalars::{self, YamlBlockScalarStyle, YamlQuotedKind};
use crate::scanner_ws::{self, YamlSpacePresence, YamlTabPolicy};
use crate::types::{
    ByteCount, ColNum, YamlByte, YamlDocumentRegion, YamlFlowState, YamlIndentLevel,
    YamlInsertAtToken, YamlLineLead, YamlLineSpanKind, YamlScanFailure, YamlScanPos,
    YamlScanTokenKind, YamlSimpleKeyAllowance, YamlSimpleKeyState, YamlStreamPhase, YamlTokenIndex,
};

/// Whether a scanned anchor/alias indicator is `&` or `*`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlAnchorOrAlias {
    /// Anchor definition `&name`.
    Anchor,
    /// Alias reference `*name`.
    Alias,
}

/// Whether `:` inside a flow sequence opened an implicit single-pair flow mapping (`[k: v]`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlImplicitFlowMap {
    /// Ordinary block or explicit flow mapping.
    Ordinary,
    /// Implicit mapping entry inside a flow sequence.
    ImplicitInSequence,
}

/// Scan and enqueue at least one next YAML 1.2 token.
pub(crate) fn fetch_next_token(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    if scanner.stream_phase == YamlStreamPhase::Pending {
        return fetch_stream_start(scanner);
    }
    scanner_ws::skip_to_next_token(scanner)?;
    scanner.stale_simple_keys()?;
    scanner.unroll_indent(YamlIndentLevel::Col(scanner.col))?;

    if scanner.is_eof() == YamlMatch::Matched {
        return fetch_stream_end(scanner);
    }

    if scanner.col.0 == 0_usize {
        if scanner.peek().0 == b'%' {
            return fetch_directive(scanner);
        }
        if scanner.next_is_document_start() == YamlMatch::Matched {
            scanner.in_document = YamlDocumentRegion::Inside;
            return fetch_document_indicator(scanner, YamlScanTokenKind::DocumentStart);
        }
        if scanner.next_is_document_end() == YamlMatch::Matched {
            scanner.in_document = YamlDocumentRegion::Outside;
            fetch_document_indicator(scanner, YamlScanTokenKind::DocumentEnd)?;
            scanner_ws::skip_ws_to_eol_only(scanner, YamlTabPolicy::SkipTabs)?;
            if scanner_chars::is_breakz(scanner.peek()) == YamlMatch::Unmatched {
                return Err(scanner.syntax_error(scanner.pos));
            }
            return Ok(());
        }
    }

    if scanner_chars::col_lt_indent(scanner.col, scanner.indent) == YamlMatch::Matched {
        return Err(scanner.syntax_error(scanner.pos));
    }

    scanner.in_document = YamlDocumentRegion::Inside;
    let cur = scanner.peek().0;
    let next = scanner.peek_nth(ByteCount(1_usize));
    match cur {
        b'[' => fetch_flow_collection_start(scanner, YamlScanTokenKind::FlowSequenceStart),
        b'{' => fetch_flow_collection_start(scanner, YamlScanTokenKind::FlowMappingStart),
        b']' => fetch_flow_collection_end(scanner, YamlScanTokenKind::FlowSequenceEnd),
        b'}' => fetch_flow_collection_end(scanner, YamlScanTokenKind::FlowMappingEnd),
        b',' => fetch_flow_entry(scanner),
        b'-' if scanner_chars::is_blank_or_breakz(next) == YamlMatch::Matched => {
            fetch_block_entry(scanner)
        }
        b'?' if scanner_chars::is_blank_or_breakz(next) == YamlMatch::Matched => fetch_key(scanner),
        b':' if scanner_chars::is_blank_or_breakz(next) == YamlMatch::Matched => {
            fetch_value(scanner)
        }
        b':' if scanner.flow_level.0 > 0_usize
            && (scanner_chars::is_flow(next) == YamlMatch::Matched
                || scanner.pos == scanner.adjacent_value_allowed_at) =>
        {
            fetch_flow_value(scanner)
        }
        b'*' => fetch_anchor_or_alias(scanner, YamlAnchorOrAlias::Alias),
        b'&' => fetch_anchor_or_alias(scanner, YamlAnchorOrAlias::Anchor),
        b'!' => fetch_tag(scanner),
        b'|' if scanner.flow_level.0 == 0_usize => {
            scanner_scalars::fetch_block_scalar(scanner, YamlBlockScalarStyle::Literal)
        }
        b'>' if scanner.flow_level.0 == 0_usize => {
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
    let tok = scanner::make_synthesized(YamlScanTokenKind::StreamStart, YamlScanPos(0_usize))?;
    scanner.buf.tokens.push_back(tok);
    scanner.buf.simple_keys.push(scanner::inactive_simple_key());
    Ok(())
}

/// Finalize any pending simple keys, unroll all block indents, and emit `StreamEnd`.
pub(crate) fn fetch_stream_end(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    while let Some(level) = scanner.buf.active_simple_keys.pop() {
        if let Some(slot) = scanner.buf.simple_keys.get_mut(level.0) {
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
    let tok = scanner::make_synthesized(YamlScanTokenKind::StreamEnd, scanner.pos)?;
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
        if scanner_chars::is_breakz(byte) == YamlMatch::Matched {
            break;
        }
        let prev_is_blank = if scanner.pos > start
            && let Some(&prev) = scanner.src.0.get(scanner.pos.0.saturating_sub(1_usize))
        {
            scanner_chars::is_blank(YamlByte(prev))
        } else {
            YamlMatch::Unmatched
        };
        if byte.0 == b'#' && prev_is_blank == YamlMatch::Matched {
            scanner_ws::eat_comment(scanner)?;
            break;
        }
        if scanner_chars::is_blank(byte) == YamlMatch::Matched {
            scanner.bump_blank();
        } else {
            scanner.bump_class(YamlByteClass::NonBlankOrBreak);
            end = scanner.pos;
        }
    }
    let tok = scanner::make_token(
        YamlScanTokenKind::Directive,
        start,
        end,
        YamlLineSpanKind::SingleLine,
    )?;
    scanner.buf.tokens.push_back(tok);
    if scanner_chars::is_break(scanner.peek()) == YamlMatch::Matched {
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
    scanner.pos = YamlScanPos(scanner.pos.0.saturating_add(3_usize));
    scanner.col = ColNum(scanner.col.0.saturating_add(3_usize));
    scanner.leading_whitespace = YamlLineLead::HasContent;
    let tok = scanner::make_token(kind, start, scanner.pos, YamlLineSpanKind::SingleLine)?;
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
    scanner_ws::skip_ws_to_eol_only(scanner, YamlTabPolicy::SkipTabs)?;
    let tok = scanner::make_token(kind, start, token_end, YamlLineSpanKind::SingleLine)?;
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
        let close_map = scanner::make_synthesized(YamlScanTokenKind::FlowMappingEnd, scanner.pos)?;
        scanner.buf.tokens.push_back(close_map);
    }

    let start = scanner.pos;
    scanner.bump();
    let token_end = scanner.pos;
    scanner_ws::skip_ws_to_eol_only(scanner, YamlTabPolicy::SkipTabs)?;

    if scanner.flow_level.0 > 0_usize {
        scanner_ws::skip_to_next_token(scanner)?;
        scanner.adjacent_value_allowed_at = scanner.pos;
    }

    let tok = scanner::make_token(kind, start, token_end, YamlLineSpanKind::SingleLine)?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan `,` separating flow collection entries.
pub(crate) fn fetch_flow_entry(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    if scanner.flow_level.0 == 0_usize {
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
            let close_map =
                scanner::make_synthesized(YamlScanTokenKind::FlowMappingEnd, scanner.pos)?;
            scanner.buf.tokens.push_back(close_map);
        }
    }

    let start = scanner.pos;
    scanner.bump();
    let token_end = scanner.pos;
    scanner_ws::skip_ws_to_eol_only(scanner, YamlTabPolicy::SkipTabs)?;
    let tok = scanner::make_token(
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
    if scanner.flow_level.0 > 0_usize
        || scanner.simple_key_allowed == YamlSimpleKeyAllowance::Forbidden
    {
        return Err(scanner.syntax_error(scanner.pos));
    }
    if let Some(prev) = scanner.buf.tokens.back()
        && matches!(
            prev.kind,
            YamlScanTokenKind::Anchor | YamlScanTokenKind::Tag
        )
        && scanner.col.0 == 0_usize
        && scanner.indent != YamlIndentLevel::Root
        && scanner_chars::offset_starts_at_col0(scanner.src, prev.start) == YamlMatch::Matched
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
    let ws = scanner_ws::skip_ws_to_eol(scanner, YamlTabPolicy::SkipTabs)?;
    if ws.found_tabs == YamlSpacePresence::Present
        && scanner.peek().0 == b'-'
        && scanner_chars::is_blank_or_breakz(scanner.peek_nth(ByteCount(1_usize)))
            == YamlMatch::Matched
    {
        return Err(scanner.syntax_error(scanner.pos));
    }
    scanner_ws::skip_ws_to_eol_only(scanner, YamlTabPolicy::SpacesOnly)?;
    if scanner_chars::is_break(scanner.peek()) == YamlMatch::Matched
        || scanner_chars::is_flow(scanner.peek()) == YamlMatch::Matched
    {
        scanner.roll_one_col_indent();
    }
    scanner.remove_simple_key()?;
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Allowed;
    let tok = scanner::make_token(
        YamlScanTokenKind::BlockEntry,
        start,
        YamlScanPos(start.0.saturating_add(1_usize)),
        YamlLineSpanKind::SingleLine,
    )?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan `?` starting an explicit mapping key.
pub(crate) fn fetch_key(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    let start = scanner.pos;
    if scanner.flow_level.0 == 0_usize {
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
    scanner.simple_key_allowed = if scanner.flow_level.0 == 0_usize {
        YamlSimpleKeyAllowance::Allowed
    } else {
        YamlSimpleKeyAllowance::Forbidden
    };
    scanner.bump();
    let token_end = scanner.pos;
    scanner_ws::skip_yaml_whitespace(scanner)?;
    if scanner.peek().0 == b'\t' {
        return Err(scanner.syntax_error(scanner.pos));
    }
    let tok = scanner::make_token(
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
    let next = scanner.peek_nth(ByteCount(1_usize)).0;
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
    if scanner.peek().0 == b'\t' {
        let ws = scanner_ws::skip_ws_to_eol(scanner, YamlTabPolicy::SkipTabs)?;
        if ws.has_yaml_ws == YamlSpacePresence::Absent
            && (scanner.peek().0 == b'-'
                || scanner_chars::is_alpha(scanner.peek()) == YamlMatch::Matched)
        {
            return Err(scanner.syntax_error(scanner.pos));
        }
    }

    if sk.state == YamlSimpleKeyState::Inactive {
        if implicit_flow == YamlImplicitFlowMap::ImplicitInSequence {
            let flow_map = scanner::make_synthesized(YamlScanTokenKind::FlowMappingStart, start)?;
            scanner.buf.tokens.push_back(flow_map);
        }
        if scanner.flow_level.0 == 0_usize {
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
        scanner.simple_key_allowed = if scanner.flow_level.0 == 0_usize {
            YamlSimpleKeyAllowance::Allowed
        } else {
            YamlSimpleKeyAllowance::Forbidden
        };
    } else {
        let insert_idx = YamlTokenIndex(sk.token_number.0.saturating_sub(scanner.tokens_parsed.0));
        let key_tok = scanner::make_synthesized(YamlScanTokenKind::Key, sk.pos)?;
        scanner.insert_token(insert_idx, key_tok);
        if implicit_flow == YamlImplicitFlowMap::ImplicitInSequence {
            if sk.line < scanner.line {
                return Err(scanner.syntax_error(start));
            }
            let flow_map = scanner::make_synthesized(YamlScanTokenKind::FlowMappingStart, sk.pos)?;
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

    let val_tok = scanner::make_token(
        YamlScanTokenKind::Value,
        start,
        YamlScanPos(start.0.saturating_add(1_usize)),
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
    if scanner.pos.0 == start.0.saturating_add(1_usize) {
        return Err(scanner.syntax_error(start));
    }
    let kind = match which {
        YamlAnchorOrAlias::Anchor => YamlScanTokenKind::Anchor,
        YamlAnchorOrAlias::Alias => YamlScanTokenKind::Alias,
    };
    let tok = scanner::make_token(kind, start, scanner.pos, YamlLineSpanKind::SingleLine)?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}

/// Scan `!tag`, `!!str`, `!handle!suffix`, or verbatim `!<uri>`.
pub(crate) fn fetch_tag(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    scanner.save_simple_key();
    scanner.simple_key_allowed = YamlSimpleKeyAllowance::Forbidden;

    let start = scanner.pos;
    if scanner.peek_nth(ByteCount(1_usize)).0 == b'<' {
        scanner.bump();
        scanner.bump();
        scanner.bump_class(YamlByteClass::UriChar);
        if scanner.peek().0 != b'>' {
            return Err(scanner.syntax_error(start));
        }
        scanner.bump();
    } else {
        scanner.bump();
        scanner.bump_class(YamlByteClass::Alpha);
        if scanner.peek().0 == b'!' {
            scanner.bump();
        }
        scanner.bump_class(YamlByteClass::TagChar);
    }

    let next = scanner.peek();
    if scanner_chars::is_blank_or_breakz(next) == YamlMatch::Unmatched
        && !(scanner.flow_level.0 > 0_usize && scanner_chars::is_flow(next) == YamlMatch::Matched)
    {
        return Err(scanner.syntax_error(start));
    }
    let tok = scanner::make_token(
        YamlScanTokenKind::Tag,
        start,
        scanner.pos,
        YamlLineSpanKind::SingleLine,
    )?;
    scanner.buf.tokens.push_back(tok);
    Ok(())
}
