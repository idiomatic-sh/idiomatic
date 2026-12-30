//! YAML 1.2 document, node, pair, and anchor/alias leaf emitters for [`YamlFlatParser`].

use crate::parser_eof::{self, YamlDocEndMark};
use crate::parser_scalars;
use crate::parser_state::YamlFlatParser;
use crate::scanner_chars::YamlMatch;
use crate::syntax::{YamlField, YamlLexToken, YamlNodeFlags, YamlNodeKind};
use crate::types::{
    FlagSlot, YamlDirectivePresence, YamlDocStartMark, YamlFlowSep, YamlKeyOrigin,
    YamlOptionalNode, YamlParseFrame, YamlPropPresence, YamlScalarStyle, YamlScanToken,
    YamlScanTokenKind, YamlTokenOrigin,
};
use ryo_parser::{NodeIndex, OpenNodeHandle, ParseError, SourceOffset, SourceSpan};

/// Grammar position of a node determining whether indentless sequences (`- ...` at key indent) are permitted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlNodePosition {
    /// Ordinary position (document body, sequence item, flow entry): bare `BlockEntry` is invalid.
    Ordinary,
    /// Mapping key or value position: bare `BlockEntry` starts an indentless block sequence.
    MappingEntry,
}

/// Whether the mapping pair already received a key span before inspecting `:`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlKeySpanState {
    /// Pair has a key node or explicit `?` span.
    Present,
    /// Pair has no key span yet (value-only `: v`).
    Absent,
}

/// Whether an anchor or tag property has already been seen on the current node wrapper.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlPropSlot {
    /// Property not yet seen on this node.
    Absent,
    /// Property already emitted on this node.
    Present,
}

/// Summary of optional `&anchor` and `!tag` properties parsed before node content.
#[derive(Clone, Copy)]
pub(crate) struct YamlParsedProps {
    /// Whether at least one anchor or tag was emitted.
    props: YamlPropPresence,
    /// Exclusive end byte offset of the last property (or node start if none).
    prop_end: SourceOffset,
}

/// Advance one step of a document's directive head, `---`, and optional body.
pub(crate) fn step_document_head(
    parser: &mut YamlFlatParser<'_, '_>,
    doc_handle: OpenNodeHandle,
    flag_slot: FlagSlot,
    head_start: SourceOffset,
    head_end: SourceOffset,
    directives: YamlDirectivePresence,
) -> Result<(), ParseError> {
    if parser.peek()?.kind == YamlScanTokenKind::Directive {
        let tok = parser.next_tok()?;
        parser_scalars::emit_directive(parser, tok)?;
        parser.frames.push(YamlParseFrame::DocumentHead {
            doc_handle,
            flag_slot,
            head_start,
            head_end: tok.end,
            directives: YamlDirectivePresence::HasDirectives,
        });
        return Ok(());
    }

    let mut start_mark = YamlDocStartMark::Implicit;
    let mut doc_end = head_end;
    if parser.peek()?.kind == YamlScanTokenKind::DocumentStart {
        let marker = parser.next_tok()?;
        parser.mark_token(YamlLexToken::DocStart);
        start_mark = YamlDocStartMark::Explicit;
        doc_end = marker.end;
    } else if directives == YamlDirectivePresence::HasDirectives {
        return Err(YamlFlatParser::syntax_err(head_start, head_end));
    } else {
        // Bare document without directives or `---`.
    }

    if parser_eof::token_starts_node(parser.peek()?.kind) == YamlMatch::Matched {
        let body_idx = parser.builder.next_index()?;
        parser.frames.push(YamlParseFrame::DocumentAfterBody {
            doc_handle,
            flag_slot,
            body_idx,
            doc_end,
            start_mark,
        });
        start_node(parser, YamlField::None, YamlNodePosition::Ordinary)
    } else {
        finish_document(parser, doc_handle, flag_slot, doc_end, start_mark)
    }
}

/// Consume optional `...`, validate document boundary, and patch `Document` metadata.
pub(crate) fn finish_document(
    parser: &mut YamlFlatParser<'_, '_>,
    doc_handle: OpenNodeHandle,
    flag_slot: FlagSlot,
    mut doc_end: SourceOffset,
    start_mark: YamlDocStartMark,
) -> Result<(), ParseError> {
    let mut end_mark = YamlDocEndMark::Implicit;
    if parser.peek()?.kind == YamlScanTokenKind::DocumentEnd {
        let marker = parser.next_tok()?;
        parser.mark_token(YamlLexToken::DocEnd);
        end_mark = YamlDocEndMark::Explicit;
        doc_end = doc_end.max(marker.end);
    } else {
        let next = parser.peek()?;
        if !matches!(
            next.kind,
            YamlScanTokenKind::StreamEnd
                | YamlScanTokenKind::DocumentStart
                | YamlScanTokenKind::Directive
        ) {
            return Err(YamlFlatParser::syntax_err(next.start, next.end));
        }
    }
    let closed = parser.builder.close_node(doc_handle, doc_end)?;
    debug_assert_eq!(closed, doc_handle.index(), "closed document must match");
    let flags = parser_eof::doc_marker_flags(start_mark, end_mark);
    if flags != YamlNodeFlags::Plain {
        if let Some(slot) = parser.node_flags.get_mut(flag_slot.0) {
            slot.flags = flags;
        }
        parser.mark_node_flag_bit(doc_handle.index())?;
    } else if flag_slot.0.saturating_add(1_usize) == parser.node_flags.len() {
        parser.node_flags.truncate(flag_slot.0);
    } else {
        // Document had no explicit markers, and subsequent body flags already occupy later slots.
    }
    Ok(())
}

/// Start parsing one `BlockMappingPair` or `FlowPair` (`Key` / `Value`).
pub(crate) fn start_pair(
    parser: &mut YamlFlatParser<'_, '_>,
    pair_kind: YamlNodeKind,
) -> Result<(), ParseError> {
    let peek = parser.peek()?;
    let pair_handle = parser
        .builder
        .open_node(pair_kind, YamlField::None, peek.start)?;
    if peek.kind == YamlScanTokenKind::Key {
        let key_tok = parser.next_tok()?;
        let origin = if key_tok.origin == YamlTokenOrigin::Source {
            parser.mark_token(YamlLexToken::Question);
            YamlKeyOrigin::Explicit
        } else {
            YamlKeyOrigin::Implicit
        };
        let after_key = parser.peek()?;
        if parser_eof::token_starts_mapping_entry(after_key.kind) == YamlMatch::Matched {
            let key_node_idx = parser.builder.next_index()?;
            parser.frames.push(YamlParseFrame::PairAfterKey {
                pair_handle,
                key_node_idx,
                key_tok_start: key_tok.start,
                origin,
            });
            return start_node(parser, YamlField::Key, YamlNodePosition::MappingEntry);
        }
        if origin == YamlKeyOrigin::Explicit {
            parser
                .builder
                .update_open_span(pair_handle, SourceSpan::new(key_tok.start, key_tok.end))?;
            return continue_pair_value(parser, pair_handle, YamlKeySpanState::Present);
        }
        return continue_pair_value(parser, pair_handle, YamlKeySpanState::Absent);
    }
    continue_pair_value(parser, pair_handle, YamlKeySpanState::Absent)
}

/// Consume optional `:` and value node for an open mapping pair.
pub(crate) fn continue_pair_value(
    parser: &mut YamlFlatParser<'_, '_>,
    pair_handle: OpenNodeHandle,
    key_span: YamlKeySpanState,
) -> Result<(), ParseError> {
    if parser.peek()?.kind == YamlScanTokenKind::Value {
        let val_tok = parser.next_tok()?;
        parser.mark_token(YamlLexToken::Colon);
        let cur_span = parser.builder.node_span(pair_handle.index())?;
        let new_start = if key_span == YamlKeySpanState::Absent {
            val_tok.start
        } else {
            cur_span.start
        };
        let new_end = cur_span.end.max(val_tok.end);
        parser
            .builder
            .update_open_span(pair_handle, SourceSpan::new(new_start, new_end))?;
        let after_val = parser.peek()?;
        if parser_eof::token_starts_mapping_entry(after_val.kind) == YamlMatch::Matched {
            let val_node_idx = parser.builder.next_index()?;
            parser.frames.push(YamlParseFrame::PairAfterValue {
                pair_handle,
                val_node_idx,
            });
            return start_node(parser, YamlField::Value, YamlNodePosition::MappingEntry);
        }
    }
    let final_end = parser.builder.node_span(pair_handle.index())?.end;
    let closed = parser.builder.close_node(pair_handle, final_end)?;
    debug_assert_eq!(closed, pair_handle.index(), "closed pair must match");
    Ok(())
}

/// Start parsing one YAML node (`BlockValue`/`FlowValue`), its properties, and content.
pub(crate) fn start_node(
    parser: &mut YamlFlatParser<'_, '_>,
    field: YamlField,
    grammar_pos: YamlNodePosition,
) -> Result<(), ParseError> {
    let first_tok = parser.peek()?;
    let wrap_handle = parser
        .builder
        .open_node(YamlNodeKind::FlowValue, field, first_tok.start)?;
    let props = parse_node_props(parser, first_tok.start)?;
    let content_tok = parser.peek()?;
    match content_tok.kind {
        YamlScanTokenKind::Alias => {
            let tok = parser.next_tok()?;
            if props.props == YamlPropPresence::WithProps {
                return Err(YamlFlatParser::syntax_err(tok.start, tok.end));
            }
            emit_alias(parser, tok)?;
            finish_leaf_wrapper(parser, wrap_handle, tok.end, YamlNodeKind::FlowValue)
        }
        YamlScanTokenKind::Scalar(style, header_ref) => {
            let tok = parser.next_tok()?;
            let wrap_kind = if matches!(style, YamlScalarStyle::Literal | YamlScalarStyle::Folded) {
                YamlNodeKind::BlockValue
            } else {
                YamlNodeKind::FlowValue
            };
            parser_scalars::emit_scalar(parser, tok, style, header_ref)?;
            finish_leaf_wrapper(parser, wrap_handle, tok.end, wrap_kind)
        }
        YamlScanTokenKind::BlockSequenceStart
        | YamlScanTokenKind::BlockMappingStart
        | YamlScanTokenKind::FlowSequenceStart
        | YamlScanTokenKind::FlowMappingStart => {
            start_collection_node(parser, wrap_handle, props, content_tok)
        }
        YamlScanTokenKind::BlockEntry if grammar_pos == YamlNodePosition::MappingEntry => {
            start_indentless_node(parser, wrap_handle, props, content_tok.start)
        }
        YamlScanTokenKind::StreamStart
        | YamlScanTokenKind::StreamEnd
        | YamlScanTokenKind::Directive
        | YamlScanTokenKind::DocumentStart
        | YamlScanTokenKind::DocumentEnd
        | YamlScanTokenKind::BlockEnd
        | YamlScanTokenKind::FlowSequenceEnd
        | YamlScanTokenKind::FlowMappingEnd
        | YamlScanTokenKind::BlockEntry
        | YamlScanTokenKind::FlowEntry
        | YamlScanTokenKind::Key
        | YamlScanTokenKind::Value
        | YamlScanTokenKind::Anchor
        | YamlScanTokenKind::Tag => {
            if props.props == YamlPropPresence::WithProps {
                finish_leaf_wrapper(parser, wrap_handle, props.prop_end, YamlNodeKind::FlowValue)
            } else {
                Err(YamlFlatParser::syntax_err(
                    content_tok.start,
                    content_tok.end,
                ))
            }
        }
    }
}

/// Parse up to one `&anchor` and one `!tag` preceding node content.
pub(crate) fn parse_node_props(
    parser: &mut YamlFlatParser<'_, '_>,
    initial_end: SourceOffset,
) -> Result<YamlParsedProps, ParseError> {
    let mut anchor_slot = YamlPropSlot::Absent;
    let mut tag_slot = YamlPropSlot::Absent;
    let mut prop_end = initial_end;

    for _ in 0_usize..3_usize {
        let cur = parser.peek()?;
        if cur.kind == YamlScanTokenKind::Anchor {
            let tok = parser.next_tok()?;
            if anchor_slot == YamlPropSlot::Present {
                return Err(YamlFlatParser::syntax_err(tok.start, tok.end));
            }
            anchor_slot = YamlPropSlot::Present;
            prop_end = tok.end;
            emit_anchor(parser, tok)?;
        } else if cur.kind == YamlScanTokenKind::Tag {
            let tok = parser.next_tok()?;
            if tag_slot == YamlPropSlot::Present {
                return Err(YamlFlatParser::syntax_err(tok.start, tok.end));
            }
            tag_slot = YamlPropSlot::Present;
            prop_end = tok.end;
            let tag_idx = parser.builder.push_leaf(
                YamlNodeKind::Tag,
                YamlField::None,
                SourceSpan::new(tok.start, tok.end),
            )?;
            debug_assert!(tag_idx > NodeIndex::ROOT, "tag leaf must follow root");
        } else {
            break;
        }
    }

    let props = if anchor_slot == YamlPropSlot::Present || tag_slot == YamlPropSlot::Present {
        YamlPropPresence::WithProps
    } else {
        YamlPropPresence::Bare
    };
    Ok(YamlParsedProps { props, prop_end })
}

/// Start an indentless `BlockSequence` node under `wrap_handle`.
pub(crate) fn start_indentless_node(
    parser: &mut YamlFlatParser<'_, '_>,
    wrap_handle: OpenNodeHandle,
    props: YamlParsedProps,
    entry_start: SourceOffset,
) -> Result<(), ParseError> {
    parser
        .builder
        .set_open_kind(wrap_handle, YamlNodeKind::BlockValue)?;
    let seq_handle =
        parser
            .builder
            .open_node(YamlNodeKind::BlockSequence, YamlField::None, entry_start)?;
    parser.frames.push(YamlParseFrame::CloseValue {
        wrap_handle,
        content_idx: seq_handle.index(),
        props: props.props,
        prop_end: props.prop_end,
    });
    parser.frames.push(YamlParseFrame::IndentlessSequence {
        seq_handle,
        start_pos: entry_start,
        first_child: YamlOptionalNode::Absent,
        last_child: YamlOptionalNode::Absent,
    });
    Ok(())
}

/// Start a delimited block or flow collection node under `wrap_handle`.
pub(crate) fn start_collection_node(
    parser: &mut YamlFlatParser<'_, '_>,
    wrap_handle: OpenNodeHandle,
    props: YamlParsedProps,
    content_tok: YamlScanToken,
) -> Result<(), ParseError> {
    let start_tok = parser.next_tok()?;
    let (kind, wrapper_kind) = if content_tok.kind == YamlScanTokenKind::BlockSequenceStart {
        (YamlNodeKind::BlockSequence, YamlNodeKind::BlockValue)
    } else if content_tok.kind == YamlScanTokenKind::BlockMappingStart {
        (YamlNodeKind::BlockMapping, YamlNodeKind::BlockValue)
    } else if content_tok.kind == YamlScanTokenKind::FlowSequenceStart {
        parser.mark_token(YamlLexToken::LBracket);
        (YamlNodeKind::FlowSequence, YamlNodeKind::FlowValue)
    } else {
        parser.mark_token(YamlLexToken::LBrace);
        (YamlNodeKind::FlowMapping, YamlNodeKind::FlowValue)
    };
    if wrapper_kind == YamlNodeKind::BlockValue {
        parser
            .builder
            .set_open_kind(wrap_handle, YamlNodeKind::BlockValue)?;
    }
    let col_handle = parser
        .builder
        .open_node(kind, YamlField::None, start_tok.start)?;
    parser.frames.push(YamlParseFrame::CloseValue {
        wrap_handle,
        content_idx: col_handle.index(),
        props: props.props,
        prop_end: props.prop_end,
    });
    let frame = if kind == YamlNodeKind::BlockSequence {
        YamlParseFrame::BlockSequence {
            seq_handle: col_handle,
            start_pos: start_tok.start,
            first_child: YamlOptionalNode::Absent,
            last_child: YamlOptionalNode::Absent,
        }
    } else if kind == YamlNodeKind::BlockMapping {
        YamlParseFrame::BlockMapping {
            map_handle: col_handle,
            start_pos: start_tok.start,
            first_child: YamlOptionalNode::Absent,
            last_child: YamlOptionalNode::Absent,
        }
    } else if kind == YamlNodeKind::FlowSequence {
        YamlParseFrame::FlowSequence {
            seq_handle: col_handle,
            sep: YamlFlowSep::EntryStart,
        }
    } else {
        YamlParseFrame::FlowMapping {
            map_handle: col_handle,
            start_pos: start_tok.start,
            first_child: YamlOptionalNode::Absent,
            last_child: YamlOptionalNode::Absent,
            sep: YamlFlowSep::EntryStart,
        }
    };
    parser.frames.push(frame);
    Ok(())
}

/// Close a `BlockValue`/`FlowValue` wrapper whose leaf/property children are already emitted.
#[inline]
pub(crate) fn finish_leaf_wrapper(
    parser: &mut YamlFlatParser<'_, '_>,
    wrap_handle: OpenNodeHandle,
    end: SourceOffset,
    kind: YamlNodeKind,
) -> Result<(), ParseError> {
    if kind != YamlNodeKind::FlowValue {
        parser.builder.set_open_kind(wrap_handle, kind)?;
    }
    let closed = parser.builder.close_node(wrap_handle, end)?;
    debug_assert_eq!(closed, wrap_handle.index(), "closed wrapper must match");
    Ok(())
}

/// Emit `Anchor` -> `AnchorName`.
pub(crate) fn emit_anchor(
    parser: &mut YamlFlatParser<'_, '_>,
    tok: YamlScanToken,
) -> Result<(), ParseError> {
    if tok.end > tok.start {
        parser.mark_token(YamlLexToken::Ampersand);
    }
    let anc_handle = parser
        .builder
        .open_node(YamlNodeKind::Anchor, YamlField::None, tok.start)?;
    let name_start = SourceOffset::from(u32::from(tok.start).saturating_add(1_u32)).min(tok.end);
    let name_idx = parser.builder.push_leaf(
        YamlNodeKind::AnchorName,
        YamlField::None,
        SourceSpan::new(name_start, tok.end),
    )?;
    debug_assert!(
        name_idx > anc_handle.index(),
        "anchor name must follow anchor"
    );
    let closed = parser.builder.close_node(anc_handle, tok.end)?;
    debug_assert_eq!(closed, anc_handle.index(), "closed anchor must match");
    Ok(())
}

/// Emit `Alias` -> `AliasName`.
pub(crate) fn emit_alias(
    parser: &mut YamlFlatParser<'_, '_>,
    tok: YamlScanToken,
) -> Result<(), ParseError> {
    if tok.end > tok.start {
        parser.mark_token(YamlLexToken::Star);
    }
    let alias_handle = parser
        .builder
        .open_node(YamlNodeKind::Alias, YamlField::None, tok.start)?;
    let name_start = SourceOffset::from(u32::from(tok.start).saturating_add(1_u32)).min(tok.end);
    let name_idx = parser.builder.push_leaf(
        YamlNodeKind::AliasName,
        YamlField::None,
        SourceSpan::new(name_start, tok.end),
    )?;
    debug_assert!(
        name_idx > alias_handle.index(),
        "alias name must follow alias"
    );
    let closed = parser.builder.close_node(alias_handle, tok.end)?;
    debug_assert_eq!(closed, alias_handle.index(), "closed alias must match");
    Ok(())
}

/// Close a `BlockValue`/`FlowValue` wrapper after its collection content completes.
pub(crate) fn step_close_value(
    parser: &mut YamlFlatParser<'_, '_>,
    wrap_handle: OpenNodeHandle,
    content_idx: NodeIndex,
    props: YamlPropPresence,
    prop_end: SourceOffset,
) -> Result<(), ParseError> {
    let content_span = parser.builder.node_span(content_idx)?;
    let wrap_span = parser.builder.node_span(wrap_handle.index())?;
    let new_start = if props == YamlPropPresence::Bare {
        content_span.start
    } else {
        wrap_span.start.min(content_span.start)
    };
    let new_end = prop_end.max(content_span.end);
    let closed = parser
        .builder
        .close_node_with_span(wrap_handle, SourceSpan::new(new_start, new_end))?;
    debug_assert_eq!(closed, wrap_handle.index(), "closed wrapper must match");
    Ok(())
}

/// Close a `BlockSequenceItem` after its child node completes.
pub(crate) fn step_close_seq_item(
    parser: &mut YamlFlatParser<'_, '_>,
    item_handle: OpenNodeHandle,
    child_idx: NodeIndex,
) -> Result<(), ParseError> {
    let child_span = parser.builder.node_span(child_idx)?;
    let item_span = parser.builder.node_span(item_handle.index())?;
    let closed = parser
        .builder
        .close_node(item_handle, item_span.end.max(child_span.end))?;
    debug_assert_eq!(closed, item_handle.index(), "closed seq item must match");
    Ok(())
}

/// Update pair span after its key node completes and continue to optional `: value`.
pub(crate) fn step_pair_after_key(
    parser: &mut YamlFlatParser<'_, '_>,
    pair_handle: OpenNodeHandle,
    key_node_idx: NodeIndex,
    key_tok_start: SourceOffset,
    origin: YamlKeyOrigin,
) -> Result<(), ParseError> {
    let key_span = parser.builder.node_span(key_node_idx)?;
    let pair_span = parser.builder.node_span(pair_handle.index())?;
    let pair_start = match origin {
        YamlKeyOrigin::Explicit => key_tok_start,
        YamlKeyOrigin::Implicit => key_span.start,
    };
    parser.builder.update_open_span(
        pair_handle,
        SourceSpan::new(pair_start, pair_span.end.max(key_span.end)),
    )?;
    continue_pair_value(parser, pair_handle, YamlKeySpanState::Present)
}

/// Close a mapping pair after its value node completes.
pub(crate) fn step_pair_after_value(
    parser: &mut YamlFlatParser<'_, '_>,
    pair_handle: OpenNodeHandle,
    val_node_idx: NodeIndex,
) -> Result<(), ParseError> {
    let val_span = parser.builder.node_span(val_node_idx)?;
    let pair_span = parser.builder.node_span(pair_handle.index())?;
    let closed = parser
        .builder
        .close_node(pair_handle, pair_span.end.max(val_span.end))?;
    debug_assert_eq!(closed, pair_handle.index(), "closed pair must match");
    Ok(())
}
