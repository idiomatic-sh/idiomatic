//! Single-pass strictly iterative O(1)-call-stack flat-preorder RFC 8259 and JSONC parser.

use crate::constants::{BYTES_PER_NODE_ESTIMATE, MIN_NODE_CAP};
use crate::grammar::{
    JsonEmptyRoot, JsonGrammar, JsonTrailingComma, JsoncGrammar, StrictJsonGrammar,
};
use crate::scan::{self, JsonByte, JsonCursor, JsonScannedScalar};
use crate::types::{
    JsonEscapeState, JsonField, JsonNodeKind, JsonOpenContainer, JsonOpenMember, JsonParser,
    JsonParserSession, JsonParserStorage, JsoncParser, JsoncParserSession,
};
use ryo_parser::{
    BufferCapacity, NodeIndex, ParseError, ParsedTree, ParserServicePort, ParserSessionServicePort,
    ParserSource, ParserStorageServicePort as _, SourceOffset, checked_offset,
};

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

/// Stateful iterative parser bundling byte cursor and reusable flat preorder storage.
struct JsonParserDriver<'a, 's> {
    /// Byte cursor over UTF-8 source text.
    cursor: JsonCursor<'a>,
    /// Reusable flat-node builder and explicit open-container stack.
    storage: &'s mut JsonParserStorage,
}

/// Internal static dispatch linking stateless parser structs to their specialized grammars.
trait JsonParserDispatch {
    /// Parse `source` into reusable `storage`.
    fn parse_source<'a>(
        &self,
        source: ParserSource<'a>,
        storage: &'a mut JsonParserStorage,
    ) -> Result<ParsedTree<'a, JsonNodeKind, JsonField, ()>, ParseError>;
}

/// Map string escape classification to the compact 1-byte [`JsonNodeKind`].
#[inline]
const fn string_kind(escaped: JsonEscapeState) -> JsonNodeKind {
    match escaped {
        JsonEscapeState::Plain => JsonNodeKind::String,
        JsonEscapeState::Escaped => JsonNodeKind::EscapedString,
    }
}

/// Resolve the incoming [`JsonField`] role for a value node parsed in state `expect`.
#[inline]
const fn value_field(expect: JsonParseExpect) -> JsonField {
    match expect {
        JsonParseExpect::RootValue | JsonParseExpect::ObjectValue => JsonField::Value,
        JsonParseExpect::ObjectFirstKeyOrClose
        | JsonParseExpect::ObjectKeyAfterComma
        | JsonParseExpect::ObjectColon
        | JsonParseExpect::ObjectCommaOrClose
        | JsonParseExpect::ArrayFirstOrClose
        | JsonParseExpect::ArrayValueAfterComma
        | JsonParseExpect::ArrayCommaOrClose
        | JsonParseExpect::Eof => JsonField::None,
    }
}

impl JsonParserDriver<'_, '_> {
    /// Close an active object member after its value finishes at `value_end` and return the next state.
    #[inline]
    fn finish_value(&mut self, value_end: SourceOffset) -> Result<JsonParseExpect, ParseError> {
        let Some(frame) = self.storage.stack.last_mut() else {
            return Ok(JsonParseExpect::Eof);
        };
        match frame {
            JsonOpenContainer::Object { open_member, .. } => {
                if let JsonOpenMember::Open(member_handle) = *open_member {
                    *open_member = JsonOpenMember::None;
                    let closed = self.storage.builder.close_node(member_handle, value_end)?;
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
        if let Some(frame) = self.storage.stack.pop() {
            let handle = match frame {
                JsonOpenContainer::Object { handle, .. } | JsonOpenContainer::Array { handle } => {
                    handle
                }
            };
            let closed = self.storage.builder.close_node(handle, close_end)?;
            debug_assert_eq!(closed, handle.index(), "closed container must match");
        }
        self.finish_value(close_end)
    }

    /// Parse one JSON value at `self.cursor.pos`, appending flat node(s) into `self.storage.builder`.
    fn parse_value_step(&mut self, expect: JsonParseExpect) -> Result<JsonParseExpect, ParseError> {
        let JsonByte::Byte(byte) = self.cursor.peek() else {
            return Err(scan::err_span(
                self.cursor.pos,
                self.cursor.pos,
                "unexpected end of input",
            ));
        };
        if byte == b'{' || byte == b'[' {
            let start_pos = self.cursor.pos;
            let start = checked_offset(start_pos)?;
            self.cursor.pos = start_pos.saturating_add(1_usize);
            let field = value_field(expect);
            if byte == b'{' {
                let handle = self
                    .storage
                    .builder
                    .open_node(JsonNodeKind::Object, field, start)?;
                self.storage.stack.push(JsonOpenContainer::Object {
                    handle,
                    open_member: JsonOpenMember::None,
                });
                return Ok(JsonParseExpect::ObjectFirstKeyOrClose);
            }
            let handle = self
                .storage
                .builder
                .open_node(JsonNodeKind::Array, field, start)?;
            self.storage.stack.push(JsonOpenContainer::Array { handle });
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
            b't' => self.cursor.scan_keyword(b"true", JsonNodeKind::Boolean)?,
            b'f' => self.cursor.scan_keyword(b"false", JsonNodeKind::Boolean)?,
            b'n' => self.cursor.scan_keyword(b"null", JsonNodeKind::Null)?,
            _ => {
                return Err(scan::err_char_span(
                    self.cursor.text,
                    self.cursor.pos,
                    "unexpected character",
                ));
            }
        };
        let leaf_idx =
            self.storage
                .builder
                .push_leaf(scalar.kind, value_field(expect), scalar.span)?;
        debug_assert!(
            leaf_idx > NodeIndex::ROOT,
            "scalar leaf must follow root JsonText"
        );
        self.finish_value(scalar.span.end)
    }

    /// Parse one object member key string and emit `Member` + key string nodes.
    fn parse_member_key(&mut self) -> Result<JsonParseExpect, ParseError> {
        if self.cursor.peek() != JsonByte::Byte(b'"') {
            return Err(scan::err_char_span(
                self.cursor.text,
                self.cursor.pos,
                "expected object member string key",
            ));
        }
        let key = self.cursor.scan_string()?;
        let member_handle = self.storage.builder.open_node(
            JsonNodeKind::Member,
            JsonField::None,
            key.span.start,
        )?;
        let key_idx =
            self.storage
                .builder
                .push_leaf(string_kind(key.escaped), JsonField::Name, key.span)?;
        debug_assert!(
            key_idx > member_handle.index(),
            "member key leaf must follow member node"
        );
        if let Some(JsonOpenContainer::Object { open_member, .. }) = self.storage.stack.last_mut() {
            *open_member = JsonOpenMember::Open(member_handle);
        }
        Ok(JsonParseExpect::ObjectColon)
    }

    /// Advance one object-position state (`ObjectFirstKeyOrClose`, `ObjectKeyAfterComma`,
    /// `ObjectColon`, `ObjectCommaOrClose`) specialized to grammar `G`.
    #[inline]
    fn step_object_state<G>(
        &mut self,
        expect: JsonParseExpect,
    ) -> Result<JsonParseExpect, ParseError>
    where
        G: JsonGrammar,
    {
        match expect {
            JsonParseExpect::ObjectFirstKeyOrClose => match self.cursor.peek() {
                JsonByte::Byte(b'}') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    let end = checked_offset(self.cursor.pos)?;
                    self.close_container(end)
                }
                JsonByte::Byte(_) => self.parse_member_key(),
                JsonByte::Eof => Err(scan::err_span(
                    self.cursor.pos,
                    self.cursor.pos,
                    "unterminated object",
                )),
            },
            JsonParseExpect::ObjectKeyAfterComma => match self.cursor.peek() {
                JsonByte::Byte(b'}') if G::trailing_comma() == JsonTrailingComma::Allow => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    let end = checked_offset(self.cursor.pos)?;
                    self.close_container(end)
                }
                JsonByte::Byte(_) => self.parse_member_key(),
                JsonByte::Eof => Err(scan::err_span(
                    self.cursor.pos,
                    self.cursor.pos,
                    "unterminated object",
                )),
            },
            JsonParseExpect::ObjectColon => {
                if self.cursor.peek() != JsonByte::Byte(b':') {
                    return Err(scan::err_char_span(
                        self.cursor.text,
                        self.cursor.pos,
                        "expected `:` after object member key",
                    ));
                }
                self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                Ok(JsonParseExpect::ObjectValue)
            }
            JsonParseExpect::ObjectCommaOrClose => match self.cursor.peek() {
                JsonByte::Byte(b',') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    Ok(JsonParseExpect::ObjectKeyAfterComma)
                }
                JsonByte::Byte(b'}') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    let end = checked_offset(self.cursor.pos)?;
                    self.close_container(end)
                }
                JsonByte::Byte(_) | JsonByte::Eof => Err(scan::err_char_span(
                    self.cursor.text,
                    self.cursor.pos,
                    "expected `,` or `}` in object",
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
                "unexpected parser state",
            )),
        }
    }

    /// Advance one array-position state (`ArrayFirstOrClose`, `ArrayValueAfterComma`,
    /// `ArrayCommaOrClose`) specialized to grammar `G`.
    #[inline]
    fn step_array_state<G>(&mut self, expect: JsonParseExpect) -> Result<JsonArrayStep, ParseError>
    where
        G: JsonGrammar,
    {
        match expect {
            JsonParseExpect::ArrayFirstOrClose => match self.cursor.peek() {
                JsonByte::Byte(b']') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    let end = checked_offset(self.cursor.pos)?;
                    Ok(JsonArrayStep::Next(self.close_container(end)?))
                }
                JsonByte::Byte(_) => Ok(JsonArrayStep::ParseValue),
                JsonByte::Eof => Err(scan::err_span(
                    self.cursor.pos,
                    self.cursor.pos,
                    "unterminated array",
                )),
            },
            JsonParseExpect::ArrayValueAfterComma => match self.cursor.peek() {
                JsonByte::Byte(b']') if G::trailing_comma() == JsonTrailingComma::Allow => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    let end = checked_offset(self.cursor.pos)?;
                    Ok(JsonArrayStep::Next(self.close_container(end)?))
                }
                JsonByte::Byte(_) => Ok(JsonArrayStep::ParseValue),
                JsonByte::Eof => Err(scan::err_span(
                    self.cursor.pos,
                    self.cursor.pos,
                    "unterminated array",
                )),
            },
            JsonParseExpect::ArrayCommaOrClose => match self.cursor.peek() {
                JsonByte::Byte(b',') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    Ok(JsonArrayStep::Next(JsonParseExpect::ArrayValueAfterComma))
                }
                JsonByte::Byte(b']') => {
                    self.cursor.pos = self.cursor.pos.saturating_add(1_usize);
                    let end = checked_offset(self.cursor.pos)?;
                    Ok(JsonArrayStep::Next(self.close_container(end)?))
                }
                JsonByte::Byte(_) | JsonByte::Eof => Err(scan::err_char_span(
                    self.cursor.text,
                    self.cursor.pos,
                    "expected `,` or `]` in array",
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
                "unexpected parser state",
            )),
        }
    }
}

/// Parse `source` into `storage` using compile-time grammar `G`, lending a validated flat preorder tree.
pub(crate) fn parse_with_grammar<'a, G>(
    source: ParserSource<'a>,
    storage: &'a mut JsonParserStorage,
) -> Result<ParsedTree<'a, JsonNodeKind, JsonField, ()>, ParseError>
where
    G: JsonGrammar,
{
    storage.reset_storage();
    let text = source.as_ref();
    let total_end = checked_offset(text.len())?;
    let estimated = (text.len() / BYTES_PER_NODE_ESTIMATE).max(MIN_NODE_CAP);
    storage
        .builder
        .reserve_nodes(BufferCapacity::from(estimated));
    let root_handle =
        storage
            .builder
            .open_node(JsonNodeKind::JsonText, JsonField::None, SourceOffset::ZERO)?;

    let outcome = {
        let mut driver = JsonParserDriver {
            cursor: JsonCursor::new(text),
            storage,
        };
        let mut expect = JsonParseExpect::RootValue;
        loop {
            if let Err(err) = G::skip_trivia(&mut driver.cursor) {
                break Err(err);
            }
            let step = match expect {
                JsonParseExpect::RootValue => match driver.cursor.peek() {
                    JsonByte::Eof => match G::empty_root() {
                        JsonEmptyRoot::Accept => Ok(JsonStepOutcome::Done),
                        JsonEmptyRoot::Reject(message) => Err(scan::err_span(
                            driver.cursor.pos,
                            driver.cursor.pos,
                            message,
                        )),
                    },
                    JsonByte::Byte(_) => driver
                        .parse_value_step(expect)
                        .map(JsonStepOutcome::Continue),
                },
                JsonParseExpect::Eof => match driver.cursor.peek() {
                    JsonByte::Eof => Ok(JsonStepOutcome::Done),
                    JsonByte::Byte(_) => Err(scan::err_char_span(
                        driver.cursor.text,
                        driver.cursor.pos,
                        "unexpected trailing token",
                    )),
                },
                JsonParseExpect::ObjectValue => driver
                    .parse_value_step(expect)
                    .map(JsonStepOutcome::Continue),
                JsonParseExpect::ObjectFirstKeyOrClose
                | JsonParseExpect::ObjectKeyAfterComma
                | JsonParseExpect::ObjectColon
                | JsonParseExpect::ObjectCommaOrClose => driver
                    .step_object_state::<G>(expect)
                    .map(JsonStepOutcome::Continue),
                JsonParseExpect::ArrayFirstOrClose
                | JsonParseExpect::ArrayValueAfterComma
                | JsonParseExpect::ArrayCommaOrClose => {
                    match driver.step_array_state::<G>(expect) {
                        Ok(JsonArrayStep::Next(next)) => Ok(JsonStepOutcome::Continue(next)),
                        Ok(JsonArrayStep::ParseValue) => driver
                            .parse_value_step(expect)
                            .map(JsonStepOutcome::Continue),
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
        storage.reset_storage();
        return Err(err);
    }
    match storage.builder.close_node(root_handle, total_end) {
        Ok(closed) => {
            debug_assert_eq!(closed, NodeIndex::ROOT, "root handle must close index 0");
        }
        Err(err) => {
            storage.reset_storage();
            return Err(err);
        }
    }

    if let Err(err) = storage.builder.finish_and_validate(source) {
        storage.reset_storage();
        return Err(err);
    }
    let tree = storage.builder.finish()?;
    Ok(ParsedTree { tree, extra: () })
}

impl JsonParserDispatch for JsonParser {
    #[inline]
    fn parse_source<'a>(
        &self,
        source: ParserSource<'a>,
        storage: &'a mut JsonParserStorage,
    ) -> Result<ParsedTree<'a, JsonNodeKind, JsonField, ()>, ParseError> {
        parse_with_grammar::<StrictJsonGrammar>(source, storage)
    }
}

impl JsonParserDispatch for JsoncParser {
    #[inline]
    fn parse_source<'a>(
        &self,
        source: ParserSource<'a>,
        storage: &'a mut JsonParserStorage,
    ) -> Result<ParsedTree<'a, JsonNodeKind, JsonField, ()>, ParseError> {
        parse_with_grammar::<JsoncGrammar>(source, storage)
    }
}

impl ParserServicePort for JsonParser {
    type Kind = JsonNodeKind;
    type Field = JsonField;
    type Storage = JsonParserStorage;
    type Extra = ();
    type Session<'a> = JsonParserSession<'a>;

    #[inline]
    fn storage(&self) -> Self::Storage {
        JsonParserStorage::empty()
    }
}

impl ParserSessionServicePort<JsonNodeKind, JsonField, ()> for JsonParserSession<'_> {
    #[inline]
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, JsonNodeKind, JsonField, ()>, ParseError> {
        self.parser.parse_source(source, self.storage)
    }
}

impl ParserServicePort for JsoncParser {
    type Kind = JsonNodeKind;
    type Field = JsonField;
    type Storage = JsonParserStorage;
    type Extra = ();
    type Session<'a> = JsoncParserSession<'a>;

    #[inline]
    fn storage(&self) -> Self::Storage {
        JsonParserStorage::empty()
    }
}

impl ParserSessionServicePort<JsonNodeKind, JsonField, ()> for JsoncParserSession<'_> {
    #[inline]
    fn parse<'a>(
        &'a mut self,
        source: ParserSource<'a>,
    ) -> Result<ParsedTree<'a, JsonNodeKind, JsonField, ()>, ParseError> {
        self.parser.parse_source(source, self.storage)
    }
}
