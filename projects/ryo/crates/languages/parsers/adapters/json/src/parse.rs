//! Single-pass strictly iterative O(1)-call-stack flat-preorder RFC 8259 and JSONC parser.

use crate::constants::{
    BYTES_PER_NODE_ESTIMATE, ERR_EXPECTED_ARRAY_SEP, ERR_EXPECTED_COLON, ERR_EXPECTED_MEMBER_KEY,
    ERR_EXPECTED_OBJECT_SEP, ERR_EXPECTED_VALUE, ERR_UNEXPECTED_CHAR, ERR_UNEXPECTED_EOF,
    ERR_UNEXPECTED_STATE, ERR_UNEXPECTED_TRAILING_TOKEN, ERR_UNTERMINATED_ARRAY,
    ERR_UNTERMINATED_OBJECT, KW_FALSE, KW_NULL, KW_TRUE, MIN_NODE_CAP, PARSE_STACK_INIT_CAP,
    RETAIN_NODE_CAP, RETAIN_STACK_CAP,
};
use crate::scan::{self, JsonByte, JsonCursor, JsonScannedScalar};
use crate::types::{
    ErrorMessage, EscapeState, Field, JsonArena, JsonBytePos, JsonFlatBuffer, JsonKeyword,
    JsonOpenContainer, JsonOpenHandle, JsonOpenMember, JsonRawByte, JsonSource, JsonTrailingComma,
    NodeKind,
};
use ryo_parser::tree::errors::ParseError;
use ryo_parser::tree::schema::{NodeIndex, SourceOffset};
use ryo_parser::tree::types::{BufferCapacity, BuilderCapacity, ParsedTree, ParserSource};

/// Active state of the iterative JSON/JSONC parser state machine.
#[derive(Clone, Copy, PartialEq, Eq)]
enum JsonParseExpect {
    /// Expecting top-level value (or EOF in JSONC).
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
enum JsonStepOutcome {
    /// Continue parsing in the next state.
    Continue(JsonParseExpect),
    /// Document parsed cleanly to EOF.
    Done,
}

/// Outcome of stepping one array-position state without deepening private call chains.
enum JsonArrayStep {
    /// Advance directly to the next parser state.
    Next(JsonParseExpect),
    /// Parse an element value at the current cursor position.
    ParseValue,
}

/// Mutable per-document parse state bundled into a single passive data argument.
struct JsonParseWork<'a, 's> {
    /// Byte cursor over UTF-8 source text.
    cursor: JsonCursor<'a>,
    /// Reusable flat-node builder and explicit open-container stack.
    arena: &'s mut JsonArena,
}

/// Map string escape classification to the compact 1-byte [`NodeKind`].
#[inline]
const fn string_kind(escaped: EscapeState) -> NodeKind {
    match escaped {
        EscapeState::Plain => NodeKind::String,
        EscapeState::Escaped => NodeKind::EscapedString,
    }
}

/// Resolve the incoming [`Field`] role for a value node parsed in state `expect`.
#[inline]
const fn value_field(expect: JsonParseExpect) -> Field {
    match expect {
        JsonParseExpect::RootValue | JsonParseExpect::ObjectValue => Field::Value,
        JsonParseExpect::ObjectFirstKeyOrClose
        | JsonParseExpect::ObjectKeyAfterComma
        | JsonParseExpect::ObjectColon
        | JsonParseExpect::ObjectCommaOrClose
        | JsonParseExpect::ArrayFirstOrClose
        | JsonParseExpect::ArrayValueAfterComma
        | JsonParseExpect::ArrayCommaOrClose
        | JsonParseExpect::Eof => Field::None,
    }
}

impl JsonArena {
    /// Allocate fresh empty arena buffers with default initial stack capacity.
    #[inline]
    pub(crate) fn empty() -> Self {
        Self {
            builder: JsonFlatBuffer::with_capacity(BuilderCapacity {
                nodes: BufferCapacity::from(0_usize),
                frames: BufferCapacity::from(PARSE_STACK_INIT_CAP),
            }),
            stack: Vec::with_capacity(PARSE_STACK_INIT_CAP),
        }
    }

    /// Return the maximum retained element capacity across builder and container stack.
    #[inline]
    pub(crate) fn retained_capacity(&self) -> BufferCapacity {
        let nodes_cap = usize::from(self.builder.retained_node_capacity());
        let frames_cap = usize::from(self.builder.retained_frame_capacity());
        let stack_cap = self.stack.capacity();
        BufferCapacity::from(nodes_cap.max(frames_cap).max(stack_cap))
    }

    /// Close an active object member after its value finishes at `value_end` and return the next state.
    #[inline]
    fn finish_value(&mut self, value_end: SourceOffset) -> Result<JsonParseExpect, ParseError> {
        let Some(frame) = self.stack.last_mut() else {
            return Ok(JsonParseExpect::Eof);
        };
        match frame {
            JsonOpenContainer::Object { open_member, .. } => {
                if let JsonOpenMember::Open(member_handle) = *open_member {
                    *open_member = JsonOpenMember::None;
                    let closed = self.builder.close_node(member_handle, value_end)?;
                    debug_assert_eq!(closed, member_handle.index(), "closed member must match");
                }
                Ok(JsonParseExpect::ObjectCommaOrClose)
            }
            JsonOpenContainer::Array { .. } => Ok(JsonParseExpect::ArrayCommaOrClose),
        }
    }

    /// Close the active `{ ... }` or `[ ... ]` container at `close_end` and advance to parent state.
    #[inline]
    fn close_container(&mut self, close_end: SourceOffset) -> Result<JsonParseExpect, ParseError> {
        if let Some(frame) = self.stack.pop() {
            let handle = match frame {
                JsonOpenContainer::Object { handle, .. } | JsonOpenContainer::Array { handle } => {
                    handle
                }
            };
            let closed = self.builder.close_node(handle, close_end)?;
            debug_assert_eq!(closed, handle.index(), "closed container must match");
        }
        let Some(parent) = self.stack.last_mut() else {
            return Ok(JsonParseExpect::Eof);
        };
        match parent {
            JsonOpenContainer::Object { open_member, .. } => {
                if let JsonOpenMember::Open(member_handle) = *open_member {
                    *open_member = JsonOpenMember::None;
                    let closed = self.builder.close_node(member_handle, close_end)?;
                    debug_assert_eq!(closed, member_handle.index(), "closed member must match");
                }
                Ok(JsonParseExpect::ObjectCommaOrClose)
            }
            JsonOpenContainer::Array { .. } => Ok(JsonParseExpect::ArrayCommaOrClose),
        }
    }
    /// Clear all per-file state and shrink retained scratch capacities back to bounded caps.
    #[inline]
    pub(crate) fn reset_storage(&mut self) {
        self.builder.reset(BuilderCapacity {
            nodes: BufferCapacity::from(RETAIN_NODE_CAP),
            frames: BufferCapacity::from(RETAIN_STACK_CAP),
        });
        self.stack.clear();
        if self.stack.capacity() > RETAIN_STACK_CAP {
            self.stack.shrink_to(RETAIN_STACK_CAP);
        }
    }

    /// Prepare storage capacity and open the root `JsonText` node for `source`.
    #[inline]
    fn begin_document(&mut self, source: ParserSource<'_>) -> Result<JsonOpenHandle, ParseError> {
        self.reset_storage();
        let text = source.as_ref();
        let estimated = (text.len() / BYTES_PER_NODE_ESTIMATE).max(MIN_NODE_CAP);
        self.builder.reserve_nodes(BufferCapacity::from(estimated));
        self.builder
            .open_node(NodeKind::JsonText, Field::None, SourceOffset::ZERO)
    }

    /// Close root `JsonText`, validate flat-tree invariants, and lend the validated tree.
    #[inline]
    fn finish_document<'a>(
        &'a mut self,
        source: ParserSource<'a>,
        root_handle: JsonOpenHandle,
        total_end: SourceOffset,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ()>, ParseError> {
        match self.builder.close_node(root_handle, total_end) {
            Ok(closed) => {
                debug_assert_eq!(closed, NodeIndex::ROOT, "root handle must close index 0");
            }
            Err(err) => {
                self.reset_storage();
                return Err(err);
            }
        }
        if let Err(err) = self.builder.validate_finished(source) {
            self.reset_storage();
            return Err(err);
        }
        let tree = self.builder.finish()?;
        Ok(ParsedTree { tree, extra: () })
    }

    /// Parse strict RFC 8259 JSON into `self` and lend a validated flat preorder tree.
    pub(crate) fn parse_strict<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ()>, ParseError> {
        let total_end = SourceOffset::try_from(source.as_ref().len())?;
        let root_handle = self.begin_document(source)?;
        let outcome = {
            let mut work = JsonParseWork {
                cursor: JsonCursor::new(JsonSource(source.as_ref())),
                arena: self,
            };
            let mut expect = JsonParseExpect::RootValue;
            loop {
                work.cursor.skip_strict_whitespace();
                let step = match expect {
                    JsonParseExpect::RootValue => match work.cursor.peek() {
                        JsonByte::Eof => Err(scan::err_span(
                            work.cursor.pos,
                            work.cursor.pos,
                            ErrorMessage(ERR_EXPECTED_VALUE),
                        )),
                        JsonByte::Byte(_) => {
                            work.parse_value_step(expect).map(JsonStepOutcome::Continue)
                        }
                    },
                    JsonParseExpect::Eof => match work.cursor.peek() {
                        JsonByte::Eof => Ok(JsonStepOutcome::Done),
                        JsonByte::Byte(_) => Err(scan::err_char_span(
                            work.cursor.text,
                            work.cursor.pos,
                            ErrorMessage(ERR_UNEXPECTED_TRAILING_TOKEN),
                        )),
                    },
                    JsonParseExpect::ObjectValue => {
                        work.parse_value_step(expect).map(JsonStepOutcome::Continue)
                    }
                    JsonParseExpect::ObjectFirstKeyOrClose
                    | JsonParseExpect::ObjectKeyAfterComma
                    | JsonParseExpect::ObjectColon
                    | JsonParseExpect::ObjectCommaOrClose => work
                        .step_object_state(expect, JsonTrailingComma::Forbid)
                        .map(JsonStepOutcome::Continue),
                    JsonParseExpect::ArrayFirstOrClose
                    | JsonParseExpect::ArrayValueAfterComma
                    | JsonParseExpect::ArrayCommaOrClose => {
                        match work.step_array_state(expect, JsonTrailingComma::Forbid) {
                            Ok(JsonArrayStep::Next(next)) => Ok(JsonStepOutcome::Continue(next)),
                            Ok(JsonArrayStep::ParseValue) => {
                                work.parse_value_step(expect).map(JsonStepOutcome::Continue)
                            }
                            Err(err) => Err(err),
                        }
                    }
                };
                match step {
                    Ok(JsonStepOutcome::Continue(next)) => expect = next,
                    Ok(JsonStepOutcome::Done) => break Ok(()),
                    Err(err) => break Err(err),
                }
            }
        };
        if let Err(err) = outcome {
            self.reset_storage();
            return Err(err);
        }
        self.finish_document(source, root_handle, total_end)
    }

    /// Parse JSON with comments and trailing commas (JSONC) into `self` and lend a validated flat preorder tree.
    pub(crate) fn parse_jsonc<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, NodeKind, Field, ()>, ParseError> {
        let total_end = SourceOffset::try_from(source.as_ref().len())?;
        let root_handle = self.begin_document(source)?;
        let outcome = {
            let mut work = JsonParseWork {
                cursor: JsonCursor::new(JsonSource(source.as_ref())),
                arena: self,
            };
            let mut expect = JsonParseExpect::RootValue;
            loop {
                if let Err(err) = work.cursor.skip_jsonc_trivia() {
                    break Err(err);
                }
                let step = match expect {
                    JsonParseExpect::RootValue => match work.cursor.peek() {
                        JsonByte::Eof => Ok(JsonStepOutcome::Done),
                        JsonByte::Byte(_) => {
                            work.parse_value_step(expect).map(JsonStepOutcome::Continue)
                        }
                    },
                    JsonParseExpect::Eof => match work.cursor.peek() {
                        JsonByte::Eof => Ok(JsonStepOutcome::Done),
                        JsonByte::Byte(_) => Err(scan::err_char_span(
                            work.cursor.text,
                            work.cursor.pos,
                            ErrorMessage(ERR_UNEXPECTED_TRAILING_TOKEN),
                        )),
                    },
                    JsonParseExpect::ObjectValue => {
                        work.parse_value_step(expect).map(JsonStepOutcome::Continue)
                    }
                    JsonParseExpect::ObjectFirstKeyOrClose
                    | JsonParseExpect::ObjectKeyAfterComma
                    | JsonParseExpect::ObjectColon
                    | JsonParseExpect::ObjectCommaOrClose => work
                        .step_object_state(expect, JsonTrailingComma::Allow)
                        .map(JsonStepOutcome::Continue),
                    JsonParseExpect::ArrayFirstOrClose
                    | JsonParseExpect::ArrayValueAfterComma
                    | JsonParseExpect::ArrayCommaOrClose => {
                        match work.step_array_state(expect, JsonTrailingComma::Allow) {
                            Ok(JsonArrayStep::Next(next)) => Ok(JsonStepOutcome::Continue(next)),
                            Ok(JsonArrayStep::ParseValue) => {
                                work.parse_value_step(expect).map(JsonStepOutcome::Continue)
                            }
                            Err(err) => Err(err),
                        }
                    }
                };
                match step {
                    Ok(JsonStepOutcome::Continue(next)) => expect = next,
                    Ok(JsonStepOutcome::Done) => break Ok(()),
                    Err(err) => break Err(err),
                }
            }
        };
        if let Err(err) = outcome {
            self.reset_storage();
            return Err(err);
        }
        self.finish_document(source, root_handle, total_end)
    }
}

impl JsonParseWork<'_, '_> {
    /// Parse one JSON value at `self.cursor.pos`, appending flat node(s) into `self.arena.builder`.
    fn parse_value_step(&mut self, expect: JsonParseExpect) -> Result<JsonParseExpect, ParseError> {
        let JsonByte::Byte(JsonRawByte(byte)) = self.cursor.peek() else {
            return Err(scan::err_span(
                self.cursor.pos,
                self.cursor.pos,
                ErrorMessage(ERR_UNEXPECTED_EOF),
            ));
        };
        if byte == b'{' || byte == b'[' {
            let start_pos = self.cursor.pos;
            let start = SourceOffset::try_from(start_pos.0)?;
            self.cursor.pos = JsonBytePos(start_pos.0.saturating_add(1_usize));
            let field = value_field(expect);
            if byte == b'{' {
                let handle = self
                    .arena
                    .builder
                    .open_node(NodeKind::Object, field, start)?;
                self.arena.stack.push(JsonOpenContainer::Object {
                    handle,
                    open_member: JsonOpenMember::None,
                });
                return Ok(JsonParseExpect::ObjectFirstKeyOrClose);
            }
            let handle = self
                .arena
                .builder
                .open_node(NodeKind::Array, field, start)?;
            self.arena.stack.push(JsonOpenContainer::Array { handle });
            return Ok(JsonParseExpect::ArrayFirstOrClose);
        }
        let scalar = match byte {
            b'"' => {
                let scanned = self.cursor.scan_string()?;
                JsonScannedScalar {
                    span: scanned.span,
                    kind: string_kind(scanned.escaped),
                }
            }
            b'-' | b'0'..=b'9' => self.cursor.scan_number()?,
            b't' => self
                .cursor
                .scan_keyword(JsonKeyword(KW_TRUE), NodeKind::Boolean)?,
            b'f' => self
                .cursor
                .scan_keyword(JsonKeyword(KW_FALSE), NodeKind::Boolean)?,
            b'n' => self
                .cursor
                .scan_keyword(JsonKeyword(KW_NULL), NodeKind::Null)?,
            _ => {
                return Err(scan::err_char_span(
                    self.cursor.text,
                    self.cursor.pos,
                    ErrorMessage(ERR_UNEXPECTED_CHAR),
                ));
            }
        };
        let leaf_idx =
            self.arena
                .builder
                .push_leaf(scalar.kind, value_field(expect), scalar.span)?;
        debug_assert!(
            leaf_idx > NodeIndex::ROOT,
            "scalar leaf must follow root JsonText"
        );
        self.arena.finish_value(scalar.span.end)
    }

    /// Parse one object member key string and emit `Member` + key string nodes.
    fn parse_member_key(&mut self) -> Result<JsonParseExpect, ParseError> {
        if self.cursor.peek() != JsonByte::Byte(JsonRawByte(b'"')) {
            return Err(scan::err_char_span(
                self.cursor.text,
                self.cursor.pos,
                ErrorMessage(ERR_EXPECTED_MEMBER_KEY),
            ));
        }
        let key = self.cursor.scan_string()?;
        let member_handle =
            self.arena
                .builder
                .open_node(NodeKind::Member, Field::None, key.span.start)?;
        let key_kind = match key.escaped {
            EscapeState::Plain => NodeKind::String,
            EscapeState::Escaped => NodeKind::EscapedString,
        };
        let key_idx = self
            .arena
            .builder
            .push_leaf(key_kind, Field::Name, key.span)?;
        debug_assert!(
            key_idx > member_handle.index(),
            "member key leaf must follow member node"
        );
        if let Some(JsonOpenContainer::Object { open_member, .. }) = self.arena.stack.last_mut() {
            *open_member = JsonOpenMember::Open(member_handle);
        }
        Ok(JsonParseExpect::ObjectColon)
    }

    /// Advance one object-position state with compile-time trailing-comma policy.
    #[inline]
    fn step_object_state(
        &mut self,
        expect: JsonParseExpect,
        trailing_comma: JsonTrailingComma,
    ) -> Result<JsonParseExpect, ParseError> {
        match expect {
            JsonParseExpect::ObjectFirstKeyOrClose => match self.cursor.peek() {
                JsonByte::Byte(JsonRawByte(b'}')) => {
                    self.cursor.pos = JsonBytePos(self.cursor.pos.0.saturating_add(1_usize));
                    let end = SourceOffset::try_from(self.cursor.pos.0)?;
                    self.arena.close_container(end)
                }
                JsonByte::Byte(_) => self.parse_member_key(),
                JsonByte::Eof => Err(scan::err_span(
                    self.cursor.pos,
                    self.cursor.pos,
                    ErrorMessage(ERR_UNTERMINATED_OBJECT),
                )),
            },
            JsonParseExpect::ObjectKeyAfterComma => match self.cursor.peek() {
                JsonByte::Byte(JsonRawByte(b'}')) if trailing_comma == JsonTrailingComma::Allow => {
                    self.cursor.pos = JsonBytePos(self.cursor.pos.0.saturating_add(1_usize));
                    let end = SourceOffset::try_from(self.cursor.pos.0)?;
                    self.arena.close_container(end)
                }
                JsonByte::Byte(_) => self.parse_member_key(),
                JsonByte::Eof => Err(scan::err_span(
                    self.cursor.pos,
                    self.cursor.pos,
                    ErrorMessage(ERR_UNTERMINATED_OBJECT),
                )),
            },
            JsonParseExpect::ObjectColon => {
                if self.cursor.peek() != JsonByte::Byte(JsonRawByte(b':')) {
                    return Err(scan::err_char_span(
                        self.cursor.text,
                        self.cursor.pos,
                        ErrorMessage(ERR_EXPECTED_COLON),
                    ));
                }
                self.cursor.pos = JsonBytePos(self.cursor.pos.0.saturating_add(1_usize));
                Ok(JsonParseExpect::ObjectValue)
            }
            JsonParseExpect::ObjectCommaOrClose => match self.cursor.peek() {
                JsonByte::Byte(JsonRawByte(b',')) => {
                    self.cursor.pos = JsonBytePos(self.cursor.pos.0.saturating_add(1_usize));
                    Ok(JsonParseExpect::ObjectKeyAfterComma)
                }
                JsonByte::Byte(JsonRawByte(b'}')) => {
                    self.cursor.pos = JsonBytePos(self.cursor.pos.0.saturating_add(1_usize));
                    let end = SourceOffset::try_from(self.cursor.pos.0)?;
                    self.arena.close_container(end)
                }
                JsonByte::Byte(_) | JsonByte::Eof => Err(scan::err_char_span(
                    self.cursor.text,
                    self.cursor.pos,
                    ErrorMessage(ERR_EXPECTED_OBJECT_SEP),
                )),
            },
            JsonParseExpect::RootValue
            | JsonParseExpect::ObjectValue
            | JsonParseExpect::ArrayFirstOrClose
            | JsonParseExpect::ArrayValueAfterComma
            | JsonParseExpect::ArrayCommaOrClose
            | JsonParseExpect::Eof => Err(scan::err_char_span(
                self.cursor.text,
                self.cursor.pos,
                ErrorMessage(ERR_UNEXPECTED_STATE),
            )),
        }
    }

    /// Advance one array-position state with compile-time trailing-comma policy.
    #[inline]
    fn step_array_state(
        &mut self,
        expect: JsonParseExpect,
        trailing_comma: JsonTrailingComma,
    ) -> Result<JsonArrayStep, ParseError> {
        match expect {
            JsonParseExpect::ArrayFirstOrClose => match self.cursor.peek() {
                JsonByte::Byte(JsonRawByte(b']')) => {
                    self.cursor.pos = JsonBytePos(self.cursor.pos.0.saturating_add(1_usize));
                    let end = SourceOffset::try_from(self.cursor.pos.0)?;
                    Ok(JsonArrayStep::Next(self.arena.close_container(end)?))
                }
                JsonByte::Byte(_) => Ok(JsonArrayStep::ParseValue),
                JsonByte::Eof => Err(scan::err_span(
                    self.cursor.pos,
                    self.cursor.pos,
                    ErrorMessage(ERR_UNTERMINATED_ARRAY),
                )),
            },
            JsonParseExpect::ArrayValueAfterComma => match self.cursor.peek() {
                JsonByte::Byte(JsonRawByte(b']')) if trailing_comma == JsonTrailingComma::Allow => {
                    self.cursor.pos = JsonBytePos(self.cursor.pos.0.saturating_add(1_usize));
                    let end = SourceOffset::try_from(self.cursor.pos.0)?;
                    Ok(JsonArrayStep::Next(self.arena.close_container(end)?))
                }
                JsonByte::Byte(_) => Ok(JsonArrayStep::ParseValue),
                JsonByte::Eof => Err(scan::err_span(
                    self.cursor.pos,
                    self.cursor.pos,
                    ErrorMessage(ERR_UNTERMINATED_ARRAY),
                )),
            },
            JsonParseExpect::ArrayCommaOrClose => match self.cursor.peek() {
                JsonByte::Byte(JsonRawByte(b',')) => {
                    self.cursor.pos = JsonBytePos(self.cursor.pos.0.saturating_add(1_usize));
                    Ok(JsonArrayStep::Next(JsonParseExpect::ArrayValueAfterComma))
                }
                JsonByte::Byte(JsonRawByte(b']')) => {
                    self.cursor.pos = JsonBytePos(self.cursor.pos.0.saturating_add(1_usize));
                    let end = SourceOffset::try_from(self.cursor.pos.0)?;
                    Ok(JsonArrayStep::Next(self.arena.close_container(end)?))
                }
                JsonByte::Byte(_) | JsonByte::Eof => Err(scan::err_char_span(
                    self.cursor.text,
                    self.cursor.pos,
                    ErrorMessage(ERR_EXPECTED_ARRAY_SEP),
                )),
            },
            JsonParseExpect::RootValue
            | JsonParseExpect::ObjectFirstKeyOrClose
            | JsonParseExpect::ObjectKeyAfterComma
            | JsonParseExpect::ObjectColon
            | JsonParseExpect::ObjectValue
            | JsonParseExpect::ObjectCommaOrClose
            | JsonParseExpect::Eof => Err(scan::err_char_span(
                self.cursor.text,
                self.cursor.pos,
                ErrorMessage(ERR_UNEXPECTED_STATE),
            )),
        }
    }
}
