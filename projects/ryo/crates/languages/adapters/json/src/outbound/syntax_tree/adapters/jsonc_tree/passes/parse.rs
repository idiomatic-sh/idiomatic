//! Single-pass iterative flat-preorder RFC 8259 and JSONC parser writing into one reusable `Vec`.

use super::super::constants::{BYTES_PER_NODE_ESTIMATE, MIN_NODE_CAP, PARSE_STACK_INIT_CAP};
use super::super::schemas;
use super::super::types::{EscapePresence, FlatField, FlatJsonNode, FlatKind};
use super::scan::{self, Cursor, ScannedScalar, TriviaStep, err_char_span, err_span, to_u32};
use crate::domain::syntax::types::JsonDialect;
use ryo_language::walk::concepts::syntax_tree::schema::SiblingEdges;
use ryo_language::{ByteSpan, Offset};

/// Active container production on the explicit iterative parse stack.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ContainerKind {
    /// Parsing members inside `{ ... }`.
    Object,
    /// Parsing elements inside `[ ... ]`.
    Array,
}

/// Active state of the iterative JSON/JSONC parser state machine.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ParseExpect {
    /// Expecting top-level value (or EOF in JSONC dialect).
    RootValue,
    /// Just opened `{`: expecting first member string key or `}`.
    ObjectFirstKeyOrClose,
    /// Saw `,` in object: expecting next member key (or `}` in JSONC).
    ObjectKeyAfterComma,
    /// Saw member key string: expecting `:`.
    ObjectColon,
    /// Saw `:`: expecting member value.
    ObjectValue,
    /// Finished member value: expecting `,` or `}`.
    ObjectCommaOrClose,
    /// Just opened `[`: expecting first element value or `]`.
    ArrayFirstOrClose,
    /// Saw `,` in array: expecting next element value (or `]` in JSONC).
    ArrayValueAfterComma,
    /// Finished array element: expecting `,` or `]`.
    ArrayCommaOrClose,
    /// Finished top-level value: expecting only trailing trivia then EOF.
    Eof,
}

/// Outcome of one parser state-machine transition.
enum StepOutcome {
    /// Continue parsing in the next state.
    Continue(ParseExpect),
    /// Document parsed cleanly to EOF.
    Done,
}

/// Explicit stack frame tracking one open `{ ... }` or `[ ... ]` container.
#[derive(Clone, Copy)]
struct OpenContainer {
    /// Whether this container is an object or array.
    kind: ContainerKind,
    /// Preorder index of this container node inside `nodes`.
    node_idx: u32,
    /// Preorder index of the most recently appended direct child (valid when `child_count > 0`).
    last_child_idx: u32,
    /// Number of direct children appended to this container so far.
    child_count: u32,
    /// Preorder index of the currently open `Member` node when `kind == Object`.
    open_member_idx: u32,
}

/// Parent-attachment metadata for the next parsed value node.
#[derive(Clone, Copy)]
struct ValueSlot {
    /// Structural field role under parent.
    field: FlatField,
    /// Initial sibling edge state for this child.
    edges: SiblingEdges,
}

/// Stateful iterative parser bundling cursor, flat preorder node arena, and open container stack.
struct FlatParser<'a, 'n> {
    /// Byte cursor over UTF-8 source text.
    cursor: Cursor<'a>,
    /// Reusable destination flat preorder node vector.
    nodes: &'n mut Vec<FlatJsonNode>,
    /// Active open `{ ... }` and `[ ... ]` container frames.
    stack: Vec<OpenContainer>,
}

impl FlatParser<'_, '_> {
    /// Compute parent attachment slot for a value node about to be appended at `next_idx`.
    #[inline]
    fn resolve_value_slot(&mut self, expect: ParseExpect, next_idx: u32) -> ValueSlot {
        match expect {
            ParseExpect::RootValue => ValueSlot {
                field: FlatField::Value,
                edges: SiblingEdges::Neither,
            },
            ParseExpect::ObjectValue => ValueSlot {
                field: FlatField::Value,
                edges: SiblingEdges::NoNext,
            },
            ParseExpect::ArrayFirstOrClose | ParseExpect::ArrayValueAfterComma => {
                let edges = if let Some(frame) = self.stack.last_mut() {
                    let child_index = frame.child_count;
                    let sib_edges = if child_index == 0_u32 {
                        SiblingEdges::Neither
                    } else {
                        if let Some(prev) = self
                            .nodes
                            .get_mut(schemas::u32_to_usize(frame.last_child_idx))
                        {
                            prev.edges = if child_index == 1_u32 {
                                SiblingEdges::NoPrev
                            } else {
                                SiblingEdges::Both
                            };
                        }
                        SiblingEdges::NoNext
                    };
                    frame.last_child_idx = next_idx;
                    frame.child_count = child_index.saturating_add(1_u32);
                    sib_edges
                } else {
                    SiblingEdges::Neither
                };
                ValueSlot {
                    field: FlatField::None,
                    edges,
                }
            }
            ParseExpect::ObjectFirstKeyOrClose
            | ParseExpect::ObjectKeyAfterComma
            | ParseExpect::ObjectColon
            | ParseExpect::ObjectCommaOrClose
            | ParseExpect::ArrayCommaOrClose
            | ParseExpect::Eof => ValueSlot {
                field: FlatField::None,
                edges: SiblingEdges::Neither,
            },
        }
    }

    /// Patch enclosing member or root after a value ends at `value_end`, returning the next parse state.
    #[inline]
    fn finish_value(&mut self, value_end: u32) -> ParseExpect {
        let total_nodes = to_u32(self.nodes.len());
        let Some(frame) = self.stack.last() else {
            if let Some(root) = self.nodes.get_mut(0_usize) {
                root.subtree_end = total_nodes;
            }
            return ParseExpect::Eof;
        };
        match frame.kind {
            ContainerKind::Object => {
                if let Some(member) = self
                    .nodes
                    .get_mut(schemas::u32_to_usize(frame.open_member_idx))
                {
                    member.end = value_end;
                    member.subtree_end = total_nodes;
                }
                ParseExpect::ObjectCommaOrClose
            }
            ContainerKind::Array => ParseExpect::ArrayCommaOrClose,
        }
    }

    /// Close the active `{ ... }` or `[ ... ]` container at `close_end` and advance to parent state.
    #[inline]
    fn close_container(&mut self, close_end: u32) -> ParseExpect {
        let total_nodes = to_u32(self.nodes.len());
        if let Some(frame) = self.stack.pop()
            && let Some(container) = self.nodes.get_mut(schemas::u32_to_usize(frame.node_idx))
        {
            container.end = close_end;
            container.subtree_end = total_nodes;
        }
        let Some(parent) = self.stack.last() else {
            if let Some(root) = self.nodes.get_mut(0_usize) {
                root.subtree_end = total_nodes;
            }
            return ParseExpect::Eof;
        };
        match parent.kind {
            ContainerKind::Object => {
                if let Some(member) = self
                    .nodes
                    .get_mut(schemas::u32_to_usize(parent.open_member_idx))
                {
                    member.end = close_end;
                    member.subtree_end = total_nodes;
                }
                ParseExpect::ObjectCommaOrClose
            }
            ContainerKind::Array => ParseExpect::ArrayCommaOrClose,
        }
    }

    /// Parse one JSON value at `self.cursor.pos`, appending node(s) into `self.nodes`.
    fn parse_value_step(&mut self, expect: ParseExpect) -> Result<ParseExpect, ByteSpan> {
        let Some(&byte) = self.cursor.bytes.get(self.cursor.pos) else {
            return Err(err_span(self.cursor.pos, self.cursor.pos, self.cursor.bom));
        };
        if byte == b'{' || byte == b'[' {
            let kind = if byte == b'{' {
                ContainerKind::Object
            } else {
                ContainerKind::Array
            };
            let start = to_u32(self.cursor.pos);
            self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
            let node_idx = to_u32(self.nodes.len());
            let slot = self.resolve_value_slot(expect, node_idx);
            let flat_kind = match kind {
                ContainerKind::Object => FlatKind::Object,
                ContainerKind::Array => FlatKind::Array,
            };
            self.nodes.push(FlatJsonNode {
                start,
                end: start.saturating_add(1_u32),
                subtree_end: node_idx.saturating_add(1_u32),
                kind: flat_kind,
                field: slot.field,
                edges: slot.edges,
                escaped: EscapePresence::Plain,
            });
            self.stack.push(OpenContainer {
                kind,
                node_idx,
                last_child_idx: 0_u32,
                child_count: 0_u32,
                open_member_idx: 0_u32,
            });
            return Ok(match kind {
                ContainerKind::Object => ParseExpect::ObjectFirstKeyOrClose,
                ContainerKind::Array => ParseExpect::ArrayFirstOrClose,
            });
        }
        let scalar = match byte {
            b'"' => {
                let scanned = scan::scan_string(&mut self.cursor)?;
                ScannedScalar {
                    start: scanned.start,
                    end: scanned.end,
                    kind: FlatKind::String,
                    escaped: scanned.escaped,
                }
            }
            b'-' | b'0'..=b'9' => scan::scan_number(&mut self.cursor)?,
            b't' => scan::scan_keyword(&mut self.cursor, b"true", FlatKind::Boolean)?,
            b'f' => scan::scan_keyword(&mut self.cursor, b"false", FlatKind::Boolean)?,
            b'n' => scan::scan_keyword(&mut self.cursor, b"null", FlatKind::Null)?,
            _ => {
                return Err(err_char_span(
                    self.cursor.text,
                    self.cursor.pos,
                    self.cursor.bom,
                ));
            }
        };
        let node_idx = to_u32(self.nodes.len());
        let slot = self.resolve_value_slot(expect, node_idx);
        self.nodes.push(FlatJsonNode {
            start: scalar.start,
            end: scalar.end,
            subtree_end: node_idx.saturating_add(1_u32),
            kind: scalar.kind,
            field: slot.field,
            edges: slot.edges,
            escaped: scalar.escaped,
        });
        Ok(self.finish_value(scalar.end))
    }

    /// Parse one object member key string and emit `Member` + `String` (name) nodes.
    fn parse_member_key(&mut self) -> Result<ParseExpect, ByteSpan> {
        if self.cursor.bytes.get(self.cursor.pos) != Some(&b'"') {
            return Err(err_char_span(
                self.cursor.text,
                self.cursor.pos,
                self.cursor.bom,
            ));
        }
        let key = scan::scan_string(&mut self.cursor)?;
        let member_idx = to_u32(self.nodes.len());
        let key_idx = member_idx.saturating_add(1_u32);
        let edges = if let Some(frame) = self.stack.last_mut() {
            let child_index = frame.child_count;
            let sib_edges = if child_index == 0_u32 {
                SiblingEdges::Neither
            } else {
                if let Some(prev) = self
                    .nodes
                    .get_mut(schemas::u32_to_usize(frame.last_child_idx))
                {
                    prev.edges = if child_index == 1_u32 {
                        SiblingEdges::NoPrev
                    } else {
                        SiblingEdges::Both
                    };
                }
                SiblingEdges::NoNext
            };
            frame.last_child_idx = member_idx;
            frame.child_count = child_index.saturating_add(1_u32);
            frame.open_member_idx = member_idx;
            sib_edges
        } else {
            SiblingEdges::Neither
        };
        self.nodes.push(FlatJsonNode {
            start: key.start,
            end: key.end,
            subtree_end: key_idx.saturating_add(1_u32),
            kind: FlatKind::Member,
            field: FlatField::None,
            edges,
            escaped: EscapePresence::Plain,
        });
        self.nodes.push(FlatJsonNode {
            start: key.start,
            end: key.end,
            subtree_end: key_idx.saturating_add(1_u32),
            kind: FlatKind::String,
            field: FlatField::Name,
            edges: SiblingEdges::NoPrev,
            escaped: key.escaped,
        });
        Ok(ParseExpect::ObjectColon)
    }

    /// Handle object-position states (`ObjectFirstKeyOrClose`, `ObjectKeyAfterComma`, `ObjectColon`, `ObjectCommaOrClose`).
    fn advance_object_state(&mut self, expect: ParseExpect) -> Result<ParseExpect, ByteSpan> {
        let next_byte = self.cursor.bytes.get(self.cursor.pos).copied();
        match expect {
            ParseExpect::ObjectFirstKeyOrClose => match next_byte {
                Some(b'}') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    Ok(self.close_container(to_u32(self.cursor.pos)))
                }
                Some(_) => self.parse_member_key(),
                None => Err(err_span(self.cursor.pos, self.cursor.pos, self.cursor.bom)),
            },
            ParseExpect::ObjectKeyAfterComma => match next_byte {
                Some(b'}') if self.cursor.dialect == JsonDialect::Jsonc => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    Ok(self.close_container(to_u32(self.cursor.pos)))
                }
                Some(_) => self.parse_member_key(),
                None => Err(err_span(self.cursor.pos, self.cursor.pos, self.cursor.bom)),
            },
            ParseExpect::ObjectColon => {
                if next_byte != Some(b':') {
                    return Err(err_char_span(
                        self.cursor.text,
                        self.cursor.pos,
                        self.cursor.bom,
                    ));
                }
                self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                Ok(ParseExpect::ObjectValue)
            }
            ParseExpect::ObjectCommaOrClose => match next_byte {
                Some(b',') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    Ok(ParseExpect::ObjectKeyAfterComma)
                }
                Some(b'}') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    Ok(self.close_container(to_u32(self.cursor.pos)))
                }
                _ => Err(err_char_span(
                    self.cursor.text,
                    self.cursor.pos,
                    self.cursor.bom,
                )),
            },
            ParseExpect::RootValue
            | ParseExpect::ObjectValue
            | ParseExpect::ArrayFirstOrClose
            | ParseExpect::ArrayValueAfterComma
            | ParseExpect::ArrayCommaOrClose
            | ParseExpect::Eof => Err(err_char_span(
                self.cursor.text,
                self.cursor.pos,
                self.cursor.bom,
            )),
        }
    }

    /// Handle array-position states (`ArrayFirstOrClose`, `ArrayValueAfterComma`, `ArrayCommaOrClose`).
    fn advance_array_state(&mut self, expect: ParseExpect) -> Result<ParseExpect, ByteSpan> {
        let next_byte = self.cursor.bytes.get(self.cursor.pos).copied();
        match expect {
            ParseExpect::ArrayFirstOrClose => match next_byte {
                Some(b']') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    Ok(self.close_container(to_u32(self.cursor.pos)))
                }
                Some(_) => self.parse_value_step(expect),
                None => Err(err_span(self.cursor.pos, self.cursor.pos, self.cursor.bom)),
            },
            ParseExpect::ArrayValueAfterComma => match next_byte {
                Some(b']') if self.cursor.dialect == JsonDialect::Jsonc => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    Ok(self.close_container(to_u32(self.cursor.pos)))
                }
                Some(_) => self.parse_value_step(expect),
                None => Err(err_span(self.cursor.pos, self.cursor.pos, self.cursor.bom)),
            },
            ParseExpect::ArrayCommaOrClose => match next_byte {
                Some(b',') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    Ok(ParseExpect::ArrayValueAfterComma)
                }
                Some(b']') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    Ok(self.close_container(to_u32(self.cursor.pos)))
                }
                _ => Err(err_char_span(
                    self.cursor.text,
                    self.cursor.pos,
                    self.cursor.bom,
                )),
            },
            ParseExpect::RootValue
            | ParseExpect::ObjectFirstKeyOrClose
            | ParseExpect::ObjectKeyAfterComma
            | ParseExpect::ObjectColon
            | ParseExpect::ObjectValue
            | ParseExpect::ObjectCommaOrClose
            | ParseExpect::Eof => Err(err_char_span(
                self.cursor.text,
                self.cursor.pos,
                self.cursor.bom,
            )),
        }
    }
}

/// Parse `body_text` into `nodes` in preorder, returning a diagnostic span on any syntax violation.
pub(in super::super) fn parse_into_flat(
    body_text: &str,
    dialect: JsonDialect,
    bom: Offset,
    nodes: &mut Vec<FlatJsonNode>,
) -> Result<(), ByteSpan> {
    let estimated = (body_text.len() / BYTES_PER_NODE_ESTIMATE).max(MIN_NODE_CAP);
    if nodes.capacity() < estimated {
        nodes.reserve(estimated.saturating_sub(nodes.len()));
    }
    nodes.push(FlatJsonNode {
        start: 0_u32,
        end: to_u32(body_text.len()),
        subtree_end: 1_u32,
        kind: FlatKind::JsonText,
        field: FlatField::None,
        edges: SiblingEdges::Neither,
        escaped: EscapePresence::Plain,
    });

    let mut parser = FlatParser {
        cursor: Cursor {
            text: body_text,
            bytes: body_text.as_bytes(),
            pos: 0_usize,
            bom,
            dialect,
        },
        nodes,
        stack: Vec::with_capacity(PARSE_STACK_INIT_CAP),
    };
    let mut expect = ParseExpect::RootValue;

    loop {
        if let TriviaStep::Error(span) = scan::skip_trivia(&mut parser.cursor) {
            return Err(span);
        }
        let step = match expect {
            ParseExpect::RootValue => match parser.cursor.bytes.get(parser.cursor.pos) {
                None => {
                    if parser.cursor.dialect == JsonDialect::Strict {
                        return Err(ByteSpan {
                            start: Offset::from(0_u32),
                            end: Offset::from(0_u32),
                        });
                    }
                    StepOutcome::Done
                }
                Some(_) => StepOutcome::Continue(parser.parse_value_step(expect)?),
            },
            ParseExpect::Eof => match parser.cursor.bytes.get(parser.cursor.pos) {
                None => StepOutcome::Done,
                Some(_) => {
                    return Err(err_char_span(
                        parser.cursor.text,
                        parser.cursor.pos,
                        parser.cursor.bom,
                    ));
                }
            },
            ParseExpect::ObjectValue => StepOutcome::Continue(parser.parse_value_step(expect)?),
            ParseExpect::ObjectFirstKeyOrClose
            | ParseExpect::ObjectKeyAfterComma
            | ParseExpect::ObjectColon
            | ParseExpect::ObjectCommaOrClose => {
                StepOutcome::Continue(parser.advance_object_state(expect)?)
            }
            ParseExpect::ArrayFirstOrClose
            | ParseExpect::ArrayValueAfterComma
            | ParseExpect::ArrayCommaOrClose => {
                StepOutcome::Continue(parser.advance_array_state(expect)?)
            }
        };
        match step {
            StepOutcome::Continue(next) => expect = next,
            StepOutcome::Done => return Ok(()),
        }
    }
}
