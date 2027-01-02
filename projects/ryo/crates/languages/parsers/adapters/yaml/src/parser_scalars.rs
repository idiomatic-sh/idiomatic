//! YAML 1.2 directive, plain/quoted/block scalar, and escape-sequence emitters for [`YamlFlatParser`].

use crate::constants::{DIRECTIVE_TAG_BYTES, DIRECTIVE_YAML_BYTES};
use crate::parser_state::YamlFlatParser;
use crate::scalar_classify::{self, YamlEscapeScan, YamlWordHit, YamlWordSpan};
use crate::syntax::{
    BlockScalarInfo, BlockStyle, Field, IndentColumn, LexToken, NodeFlagEntry, NodeFlags, NodeKind,
};
use crate::types::{
    YamlBlockHeaderRef, YamlByteSlice, YamlLineSpanKind, YamlScalarStyle, YamlScanPos,
    YamlScanToken,
};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::{NODE_INDEX_ROOT, SourceOffset};
use ryo_parser::tree::types::SourceSpan;

/// Whether the single-pass reserved-directive parameter scanner is inside a word.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlWordPos {
    /// Currently skipping ASCII whitespace between parameters.
    InSpace,
    /// Currently inside a parameter word starting at this byte offset.
    InWord(YamlScanPos),
}

/// Emit `%YAML`, `%TAG`, or reserved directive using exact scanned byte spans.
pub(crate) fn emit_directive(
    parser: &mut YamlFlatParser<'_, '_>,
    tok: YamlScanToken,
) -> Result<(), ParseError> {
    let bytes = YamlByteSlice(parser.source.0.as_bytes());
    let lo = YamlScanPos(usize::try_from(u32::from(tok.start)).map_err(|_| ParseError::SourceTooLarge { byte_len: usize::MAX })?);
    let hi = YamlScanPos(usize::try_from(u32::from(tok.end)).map_err(|_| ParseError::SourceTooLarge { byte_len: usize::MAX })?);
    let YamlWordHit::Found(name_span) = scalar_classify::next_word_span(bytes, lo, hi)? else {
        return Err(YamlFlatParser::syntax_err(tok.start, tok.end));
    };
    let name_lo = usize::try_from(u32::from(name_span.start)).map_err(|_| ParseError::SourceTooLarge { byte_len: usize::MAX })?;
    let name_hi = usize::try_from(u32::from(name_span.end)).map_err(|_| ParseError::SourceTooLarge { byte_len: usize::MAX })?;
    let Some(name_bytes) = bytes.0.get(name_lo..name_hi) else {
        return Err(ParseError::SourceTooLarge { byte_len: name_hi });
    };
    let first_param = scalar_classify::next_word_span(bytes, YamlScanPos(name_hi), hi)?;
    let second_param = match first_param {
        YamlWordHit::Found(first) => scalar_classify::next_word_span(
            bytes,
            YamlScanPos(usize::try_from(u32::from(first.end)).map_err(|_| ParseError::SourceTooLarge { byte_len: usize::MAX })?),
            hi,
        )?,
        YamlWordHit::End => YamlWordHit::End,
    };

    if name_bytes == DIRECTIVE_YAML_BYTES
        && let YamlWordHit::Found(ver) = first_param
        && second_param == YamlWordHit::End
    {
        let dir_handle =
            parser
                .builder
                .open_node(NodeKind::YamlDirective, Field::None, tok.start)?;
        let ver_idx = parser.builder.push_leaf(
            NodeKind::YamlVersion,
            Field::None,
            SourceSpan { start: ver.start, end: ver.end },
        )?;
        debug_assert!(
            ver_idx > dir_handle.index(),
            "version must follow directive"
        );
        let closed = parser.builder.close_node(dir_handle, tok.end)?;
        debug_assert_eq!(closed, dir_handle.index(), "closed directive must match");
        return Ok(());
    }

    if name_bytes == DIRECTIVE_TAG_BYTES
        && let YamlWordHit::Found(handle) = first_param
        && let YamlWordHit::Found(prefix) = second_param
    {
        let dir_handle =
            parser
                .builder
                .open_node(NodeKind::TagDirective, Field::None, tok.start)?;
        let h_idx = parser.builder.push_leaf(
            NodeKind::TagHandle,
            Field::None,
            SourceSpan { start: handle.start, end: handle.end },
        )?;
        let p_idx = parser.builder.push_leaf(
            NodeKind::TagPrefix,
            Field::None,
            SourceSpan { start: prefix.start, end: prefix.end },
        )?;
        debug_assert!(p_idx > h_idx, "tag prefix must follow tag handle");
        let closed = parser.builder.close_node(dir_handle, tok.end)?;
        debug_assert_eq!(
            closed,
            dir_handle.index(),
            "closed tag directive must match"
        );
        return Ok(());
    }

    emit_reserved_directive(parser, tok, name_span, hi)
}

/// Emit a reserved directive node and its parameter leaves with exact byte spans in one flat pass.
pub(crate) fn emit_reserved_directive(
    parser: &mut YamlFlatParser<'_, '_>,
    tok: YamlScanToken,
    name_span: YamlWordSpan,
    hi: YamlScanPos,
) -> Result<(), ParseError> {
    let dir_handle =
        parser
            .builder
            .open_node(NodeKind::ReservedDirective, Field::None, tok.start)?;
    let name_idx = parser.builder.push_leaf(
        NodeKind::DirectiveName,
        Field::None,
        SourceSpan { start: name_span.start, end: name_span.end },
    )?;
    debug_assert!(name_idx > dir_handle.index(), "name must follow directive");
    let mut cursor = usize::try_from(u32::from(name_span.end)).map_err(|_| ParseError::SourceTooLarge { byte_len: usize::MAX })?;
    let mut word_state = YamlWordPos::InSpace;
    let bytes = parser.source.0.as_bytes();
    while cursor <= hi.0 {
        let is_ws = match bytes.get(cursor) {
            Some(byte) if cursor < hi.0 => byte.is_ascii_whitespace(),
            Some(_) | None => true,
        };
        match (word_state, is_ws) {
            (YamlWordPos::InSpace, false) => word_state = YamlWordPos::InWord(YamlScanPos(cursor)),
            (YamlWordPos::InWord(word_start), true) => {
                let param_idx = parser.builder.push_leaf(
                    NodeKind::DirectiveParameter,
                    Field::None,
                    SourceSpan { start: SourceOffset::try_from(word_start.0)?, end: SourceOffset::try_from(cursor)? },
                )?;
                debug_assert!(param_idx > name_idx, "parameter must follow directive name");
                word_state = YamlWordPos::InSpace;
            }
            (YamlWordPos::InSpace, true) | (YamlWordPos::InWord(_), false) => {}
        }
        cursor = cursor.saturating_add(1_usize);
    }
    let closed = parser.builder.close_node(dir_handle, tok.end)?;
    debug_assert_eq!(closed, dir_handle.index(), "closed directive must match");
    Ok(())
}

/// Emit a plain, quoted, or block scalar node and any leaf children or metadata.
pub(crate) fn emit_scalar(
    parser: &mut YamlFlatParser<'_, '_>,
    tok: YamlScanToken,
    style: YamlScalarStyle,
    header_ref: YamlBlockHeaderRef,
) -> Result<(), ParseError> {
    match style {
        YamlScalarStyle::Plain => {
            let (leaf_kind, flags) = if tok.lines == YamlLineSpanKind::MultiLine {
                (NodeKind::StringScalar, NodeFlags::Multiline)
            } else {
                let lo = usize::try_from(u32::from(tok.start)).map_err(|_| ParseError::SourceTooLarge { byte_len: usize::MAX })?;
                let hi = usize::try_from(u32::from(tok.end)).map_err(|_| ParseError::SourceTooLarge { byte_len: usize::MAX })?;
                let Some(slice) = parser.source.0.as_bytes().get(lo..hi) else {
                    return Err(ParseError::SourceTooLarge { byte_len: hi });
                };
                (
                    scalar_classify::classify_plain_scalar(YamlByteSlice(slice)),
                    NodeFlags::Plain,
                )
            };
            let wrap_handle =
                parser
                    .builder
                    .open_node(NodeKind::PlainScalar, Field::None, tok.start)?;
            let leaf_idx = parser.builder.push_leaf(
                leaf_kind,
                Field::None,
                SourceSpan { start: tok.start, end: tok.end },
            )?;
            if flags != NodeFlags::Plain {
                parser.node_flags.push(NodeFlagEntry {
                    node_index: wrap_handle.index(),
                    flags,
                });
                parser.mark_node_flag_bit(wrap_handle.index())?;
                parser.node_flags.push(NodeFlagEntry {
                    node_index: leaf_idx,
                    flags,
                });
                parser.mark_node_flag_bit(leaf_idx)?;
            }
            let closed = parser.builder.close_node(wrap_handle, tok.end)?;
            debug_assert_eq!(
                closed,
                wrap_handle.index(),
                "closed plain scalar must match"
            );
            Ok(())
        }
        YamlScalarStyle::SingleQuoted | YamlScalarStyle::DoubleQuoted => {
            emit_quoted_scalar(parser, tok, style)
        }
        YamlScalarStyle::Literal | YamlScalarStyle::Folded => {
            let header = parser
                .scanner
                .block_header(header_ref)
                .map_err(ParseError::from)?;
            let block_style = if style == YamlScalarStyle::Folded {
                parser.mark_token(LexToken::Greater);
                BlockStyle::Folded
            } else {
                parser.mark_token(LexToken::Pipe);
                BlockStyle::Literal
            };
            let idx = parser.builder.push_leaf(
                NodeKind::BlockScalar,
                Field::None,
                SourceSpan { start: tok.start, end: tok.end },
            )?;
            parser.block_scalars.push(BlockScalarInfo {
                node_index: idx,
                style: block_style,
                chomp: header.chomp,
                content_indent: IndentColumn::from(header.content_indent.0),
                content_start: header.content_start,
                content_end: header.content_end,
            });
            Ok(())
        }
    }
}

/// Emit a single- or double-quoted scalar and its `EscapeSequence` children.
pub(crate) fn emit_quoted_scalar(
    parser: &mut YamlFlatParser<'_, '_>,
    tok: YamlScanToken,
    style: YamlScalarStyle,
) -> Result<(), ParseError> {
    let kind = if style == YamlScalarStyle::SingleQuoted {
        parser.mark_token(LexToken::SingleQuote);
        NodeKind::SingleQuoteScalar
    } else {
        parser.mark_token(LexToken::DoubleQuote);
        NodeKind::DoubleQuoteScalar
    };
    let scalar_handle = parser.builder.open_node(kind, Field::None, tok.start)?;
    let esc_scan = if kind == NodeKind::SingleQuoteScalar {
        push_single_quote_escapes(parser, tok.start, tok.end)?
    } else {
        push_double_quote_escapes(parser, tok.start, tok.end)?
    };
    let flags = match (esc_scan, tok.lines) {
        (YamlEscapeScan::Present, YamlLineSpanKind::MultiLine) => NodeFlags::EscapedAndMultiline,
        (YamlEscapeScan::Present, YamlLineSpanKind::SingleLine) => NodeFlags::Escaped,
        (YamlEscapeScan::Absent, YamlLineSpanKind::MultiLine) => NodeFlags::Multiline,
        (YamlEscapeScan::Absent, YamlLineSpanKind::SingleLine) => NodeFlags::Plain,
    };
    let closed = parser.builder.close_node(scalar_handle, tok.end)?;
    debug_assert_eq!(closed, scalar_handle.index(), "closed scalar must match");
    if flags != NodeFlags::Plain {
        parser.node_flags.push(NodeFlagEntry {
            node_index: scalar_handle.index(),
            flags,
        });
        parser.mark_node_flag_bit(scalar_handle.index())?;
    }
    Ok(())
}

/// Append `NodeKind::EscapeSequence` children for all `''` pairs inside a single-quoted scalar.
pub(crate) fn push_single_quote_escapes(
    parser: &mut YamlFlatParser<'_, '_>,
    scalar_start: SourceOffset,
    scalar_end: SourceOffset,
) -> Result<YamlEscapeScan, ParseError> {
    let body_start = usize::try_from(u32::from(scalar_start))
        .map_err(|_| ParseError::SourceTooLarge {
            byte_len: usize::MAX,
        })?
        .saturating_add(1_usize);
    let body_end = usize::try_from(u32::from(scalar_end))
        .map_err(|_| ParseError::SourceTooLarge {
            byte_len: usize::MAX,
        })?
        .saturating_sub(1_usize);
    let Some(body) = parser.source.0.as_bytes().get(body_start..body_end) else {
        return Err(ParseError::SourceTooLarge { byte_len: body_end });
    };
    if !body.contains(&b'\'') {
        return Ok(YamlEscapeScan::Absent);
    }
    let before = parser.builder.node_count();
    let mut rel = 0_usize;
    while rel.saturating_add(1_usize) < body.len() {
        if body.get(rel) == Some(&b'\'') && body.get(rel.saturating_add(1_usize)) == Some(&b'\'') {
            let esc_start = SourceOffset::try_from(body_start.saturating_add(rel))?;
            let esc_end =
                SourceOffset::try_from(body_start.saturating_add(rel).saturating_add(2_usize))?;
            let esc_idx = parser.builder.push_leaf(
                NodeKind::EscapeSequence,
                Field::None,
                SourceSpan { start: esc_start, end: esc_end },
            )?;
            debug_assert!(esc_idx > NODE_INDEX_ROOT, "escape leaf must follow root");
            rel = rel.saturating_add(2_usize);
        } else {
            rel = rel.saturating_add(1_usize);
        }
    }
    if parser.builder.node_count() == before {
        return Ok(YamlEscapeScan::Absent);
    }
    Ok(YamlEscapeScan::Present)
}

/// Append `NodeKind::EscapeSequence` children for all `\` escapes inside a double-quoted scalar.
pub(crate) fn push_double_quote_escapes(
    parser: &mut YamlFlatParser<'_, '_>,
    scalar_start: SourceOffset,
    scalar_end: SourceOffset,
) -> Result<YamlEscapeScan, ParseError> {
    let body_start = usize::try_from(u32::from(scalar_start))
        .map_err(|_| ParseError::SourceTooLarge {
            byte_len: usize::MAX,
        })?
        .saturating_add(1_usize);
    let body_end = usize::try_from(u32::from(scalar_end))
        .map_err(|_| ParseError::SourceTooLarge {
            byte_len: usize::MAX,
        })?
        .saturating_sub(1_usize);
    let Some(body) = parser.source.0.as_bytes().get(body_start..body_end) else {
        return Err(ParseError::SourceTooLarge { byte_len: body_end });
    };
    if !body.contains(&b'\\') {
        return Ok(YamlEscapeScan::Absent);
    }
    let before = parser.builder.node_count();
    let mut rel = 0_usize;
    while let Some(&byte) = body.get(rel) {
        if byte == b'\\' {
            let esc_len =
                scalar_classify::double_quote_escape_len(YamlByteSlice(body), YamlScanPos(rel)).0;
            let esc_start = SourceOffset::try_from(body_start.saturating_add(rel))?;
            let esc_end =
                SourceOffset::try_from(body_start.saturating_add(rel).saturating_add(esc_len))?;
            let esc_idx = parser.builder.push_leaf(
                NodeKind::EscapeSequence,
                Field::None,
                SourceSpan { start: esc_start, end: esc_end },
            )?;
            debug_assert!(esc_idx > NODE_INDEX_ROOT, "escape leaf must follow root");
            rel = rel.saturating_add(esc_len);
        } else {
            rel = rel.saturating_add(1_usize);
        }
    }
    if parser.builder.node_count() == before {
        return Ok(YamlEscapeScan::Absent);
    }
    Ok(YamlEscapeScan::Present)
}
