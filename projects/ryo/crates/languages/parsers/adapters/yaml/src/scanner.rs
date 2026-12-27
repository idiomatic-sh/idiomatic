//! Pure-Rust iterative O(1)-stack YAML 1.2 scanner core: cursor, indent stack, and O(1) simple-key bookkeeping.

use crate::constants::{BOM_BYTES, EOF_BYTE, MAX_SIMPLE_KEY_BYTES, RETAIN_SCAN_STACK_CAP};
use crate::scanner_chars::{
    YamlByteClass, YamlMatch, char_count, ends_plain_scalar, indent_gt, indent_le_col,
    indent_lt_col, indent_plus_one, is_blank_or_breakz, matches_byte_class, utf8_char_width,
};
use crate::types::{
    YamlBlockEndPolicy, YamlBlockHeaderRef, YamlBlockScalarHeader, YamlIndentEntry,
    YamlIndentLevel, YamlLineSpanKind, YamlScanToken, YamlScanTokenKind, YamlScannerBuffers,
    YamlSimpleKey, YamlSimpleKeyState, YamlTokenOrigin,
};
use ryo_parser::{ParseError, SourceOffset, checked_offset};

/// Outcome of polling the next token from [`YamlScanner`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlNextToken {
    /// Concrete scanned or synthesized YAML 1.2 token.
    Token(YamlScanToken),
    /// End of token stream (after `YamlScanTokenKind::StreamEnd` was emitted).
    Done,
}

/// Failure raised while scanning YAML 1.2 input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlScanFailure {
    /// Syntax error at UTF-8 byte span `(start, end)`.
    Syntax {
        /// Valid UTF-8 inclusive start byte offset.
        start: SourceOffset,
        /// Valid UTF-8 exclusive end byte offset.
        end: SourceOffset,
    },
    /// Internal arena/coordinate limit exceeded (`u32::MAX`).
    Overflow {
        /// Byte offset or index that overflowed compact 32-bit coordinates.
        byte_len: usize,
    },
}

impl From<YamlScanFailure> for ParseError {
    #[inline]
    fn from(failure: YamlScanFailure) -> Self {
        match failure {
            YamlScanFailure::Syntax { start, end } => Self::Syntax {
                start: u32::from(start),
                end: u32::from(end),
                message: "invalid YAML 1.2 syntax",
            },
            YamlScanFailure::Overflow { byte_len } => Self::SourceTooLarge { byte_len },
        }
    }
}

/// Optional token sequence position for retroactive indentation token insertion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlInsertAtToken {
    /// Append at the back of the token queue.
    Back,
    /// Insert retroactively at global token index `token_number`.
    At(usize),
}

/// Whether the scanner is inside a flow collection (`flow_level > 0`) or block context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlFlowContext {
    /// Top-level or block context (`flow_level == 0`).
    Block,
    /// Inside one or more `[...]` or `{...}` collections (`flow_level > 0`).
    Flow,
}

/// Stream lifecycle phase of [`YamlScanner`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlStreamPhase {
    /// `StreamStart` has not yet been emitted.
    Pending,
    /// `StreamStart` has been emitted and scanning is in progress.
    Running,
    /// `StreamEnd` has been delivered to the parser.
    Finished,
}

/// Whether the next token may begin an implicit simple mapping key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlSimpleKeyAllowance {
    /// Simple key start is forbidden at the current cursor position.
    Forbidden,
    /// Next token may start a simple key candidate.
    Allowed,
}

/// Whether every byte consumed since the last line break was whitespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlLineLead {
    /// Only indentation/blank whitespace has been seen on the current line.
    WhitespaceOnly,
    /// At least one non-whitespace token byte has been seen on the current line.
    HasContent,
}

/// Whether the scanner is currently inside a YAML document body (`---` / content before `...`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum YamlDocumentRegion {
    /// Between documents (leading BOM is permitted).
    Outside,
    /// Inside an active YAML document.
    Inside,
}

/// Pure-Rust iterative YAML 1.2 scanner borrowing reusable worker [`YamlScannerBuffers`].
pub(crate) struct YamlScanner<'src, 'buf> {
    /// UTF-8 source bytes.
    pub(crate) src: &'src [u8],
    /// Current byte offset inside `src`.
    pub(crate) pos: usize,
    /// Zero-based line counter.
    pub(crate) line: usize,
    /// Zero-based character column counter.
    pub(crate) col: usize,
    /// Reusable worker scanner buffers (tokens, indents, simple keys, flow states, block headers, comments).
    pub(crate) buf: &'buf mut YamlScannerBuffers,
    /// Stream start/end lifecycle phase.
    pub(crate) stream_phase: YamlStreamPhase,
    /// Byte offset where an adjacent `:` value indicator is permitted after a JSON-like key.
    pub(crate) adjacent_value_allowed_at: usize,
    /// Whether the next token may begin a simple key.
    pub(crate) simple_key_allowed: YamlSimpleKeyAllowance,
    /// Current active block indentation level (`Root` or `Col(c)`).
    pub(crate) indent: YamlIndentLevel,
    /// Active flow nesting depth.
    pub(crate) flow_level: usize,
    /// Number of tokens already delivered to the parser.
    pub(crate) tokens_parsed: usize,
    /// Whether every byte since the last line break was whitespace.
    pub(crate) leading_whitespace: YamlLineLead,
    /// Whether the scanner is currently inside a YAML document (`---` / content before `...`).
    pub(crate) in_document: YamlDocumentRegion,
}

/// Create an inactive [`YamlSimpleKey`] slot.
#[inline]
pub(crate) const fn inactive_simple_key() -> YamlSimpleKey {
    YamlSimpleKey {
        state: YamlSimpleKeyState::Inactive,
        token_number: 0_usize,
        pos: 0_usize,
        line: 0_usize,
        col: 0_usize,
    }
}

/// Construct a source [`YamlScanToken`] with checked `SourceOffset` byte bounds.
#[inline]
pub(crate) fn make_token(
    kind: YamlScanTokenKind,
    start: usize,
    end: usize,
    lines: YamlLineSpanKind,
) -> Result<YamlScanToken, YamlScanFailure> {
    let Ok(start_off) = checked_offset(start) else {
        return Err(YamlScanFailure::Overflow { byte_len: start });
    };
    let Ok(end_off) = checked_offset(end) else {
        return Err(YamlScanFailure::Overflow { byte_len: end });
    };
    Ok(YamlScanToken {
        kind,
        start: start_off,
        end: end_off,
        origin: YamlTokenOrigin::Source,
        lines,
    })
}

/// Construct a zero-width synthesized [`YamlScanToken`] at `at`.
#[inline]
pub(crate) fn make_synthesized(
    kind: YamlScanTokenKind,
    at: usize,
) -> Result<YamlScanToken, YamlScanFailure> {
    let Ok(pos_off) = checked_offset(at) else {
        return Err(YamlScanFailure::Overflow { byte_len: at });
    };
    Ok(YamlScanToken {
        kind,
        start: pos_off,
        end: pos_off,
        origin: YamlTokenOrigin::Synthesized,
        lines: YamlLineSpanKind::SingleLine,
    })
}

impl<'src, 'buf> YamlScanner<'src, 'buf> {
    /// Initialize a pure-Rust scanner borrowing `source` and reusable `buf`.
    pub(crate) fn new(source: &'src str, buf: &'buf mut YamlScannerBuffers) -> Self {
        Self {
            src: source.as_bytes(),
            pos: 0_usize,
            line: 0_usize,
            col: 0_usize,
            buf,
            stream_phase: YamlStreamPhase::Pending,
            adjacent_value_allowed_at: usize::MAX,
            simple_key_allowed: YamlSimpleKeyAllowance::Allowed,
            indent: YamlIndentLevel::Root,
            flow_level: 0_usize,
            tokens_parsed: 0_usize,
            leading_whitespace: YamlLineLead::WhitespaceOnly,
            in_document: YamlDocumentRegion::Outside,
        }
    }

    /// Borrow a previously scanned block scalar header by [`YamlBlockHeaderRef`].
    #[inline]
    pub(crate) fn block_header(
        &self,
        header_ref: YamlBlockHeaderRef,
    ) -> Result<YamlBlockScalarHeader, YamlScanFailure> {
        let YamlBlockHeaderRef::At(idx) = header_ref else {
            return Err(YamlScanFailure::Overflow { byte_len: 0_usize });
        };
        let Ok(pos) = usize::try_from(idx) else {
            return Err(YamlScanFailure::Overflow {
                byte_len: usize::MAX,
            });
        };
        match self.buf.block_headers.get(pos) {
            Some(&header) => Ok(header),
            None => Err(YamlScanFailure::Overflow { byte_len: pos }),
        }
    }

    /// Return the next YAML 1.2 token or `YamlNextToken::Done` after `StreamEnd`.
    pub(crate) fn next_token(&mut self) -> Result<YamlNextToken, YamlScanFailure> {
        if self.stream_phase == YamlStreamPhase::Finished {
            return Ok(YamlNextToken::Done);
        }
        loop {
            let need_more = if self.buf.tokens.is_empty() {
                YamlMatch::Matched
            } else {
                self.stale_simple_keys()?;
                self.has_blocking_simple_key()
            };
            if need_more == YamlMatch::Unmatched {
                break;
            }
            crate::scanner_dispatch::fetch_next_token(self)?;
        }
        let Some(token) = self.buf.tokens.pop_front() else {
            return Err(self.syntax_error(self.pos));
        };
        self.tokens_parsed = self.tokens_parsed.saturating_add(1_usize);
        if token.kind == YamlScanTokenKind::StreamEnd {
            self.stream_phase = YamlStreamPhase::Finished;
        }
        Ok(YamlNextToken::Token(token))
    }

    /// O(1) check whether the earliest active simple key blocks emitting the front token.
    #[inline]
    fn has_blocking_simple_key(&self) -> YamlMatch {
        if let Some(&level) = self.buf.active_simple_keys.first()
            && let Some(sk) = self.buf.simple_keys.get(level)
            && sk.state != YamlSimpleKeyState::Inactive
            && sk.token_number == self.tokens_parsed
        {
            YamlMatch::Matched
        } else {
            YamlMatch::Unmatched
        }
    }

    /// Return the current flow context (`Block` vs `Flow`).
    #[inline]
    pub(crate) const fn flow_context(&self) -> YamlFlowContext {
        if self.flow_level > 0_usize {
            YamlFlowContext::Flow
        } else {
            YamlFlowContext::Block
        }
    }

    /// Peek byte at `self.pos` or `EOF_BYTE` at end of input.
    #[inline]
    pub(crate) fn peek(&self) -> u8 {
        match self.src.get(self.pos) {
            Some(&byte) => byte,
            None => EOF_BYTE,
        }
    }

    /// Peek byte `offset` bytes ahead of `self.pos` or `EOF_BYTE`.
    #[inline]
    pub(crate) fn peek_nth(&self, offset: usize) -> u8 {
        match self.src.get(self.pos.saturating_add(offset)) {
            Some(&byte) => byte,
            None => EOF_BYTE,
        }
    }

    /// Whether the scanner cursor has reached end of input.
    #[inline]
    pub(crate) const fn is_eof(&self) -> YamlMatch {
        if self.pos >= self.src.len() {
            YamlMatch::Matched
        } else {
            YamlMatch::Unmatched
        }
    }

    /// Build a syntax error spanning one full UTF-8 character at `at` (always UTF-8 char-boundary aligned).
    #[inline]
    pub(crate) fn syntax_error(&self, at: usize) -> YamlScanFailure {
        let clamped = at.min(self.src.len());
        let width = match self.src.get(clamped) {
            Some(&byte) => utf8_char_width(byte),
            None => 0_usize,
        };
        let end = clamped.saturating_add(width).min(self.src.len());
        let Ok(start_off) = checked_offset(clamped) else {
            return YamlScanFailure::Overflow { byte_len: clamped };
        };
        let Ok(end_off) = checked_offset(end) else {
            return YamlScanFailure::Overflow { byte_len: end };
        };
        YamlScanFailure::Syntax {
            start: start_off,
            end: end_off,
        }
    }

    /// Build a syntax error at an exact existing UTF-8 `SourceOffset` span.
    #[inline]
    pub(crate) const fn syntax_error_span(
        start: SourceOffset,
        end: SourceOffset,
    ) -> YamlScanFailure {
        YamlScanFailure::Syntax { start, end }
    }

    /// Advance past one UTF-8 character (not a line break) and clear `leading_whitespace`.
    #[inline]
    pub(crate) fn bump(&mut self) {
        let Some(&byte) = self.src.get(self.pos) else {
            return;
        };
        let width = utf8_char_width(byte);
        self.pos = self.pos.saturating_add(width).min(self.src.len());
        self.col = self.col.saturating_add(1_usize);
        self.leading_whitespace = YamlLineLead::HasContent;
    }

    /// Advance past one ASCII blank (`' '` or `'\t'`) preserving `leading_whitespace`.
    #[inline]
    pub(crate) fn bump_blank(&mut self) {
        self.pos = self.pos.saturating_add(1_usize);
        self.col = self.col.saturating_add(1_usize);
    }

    /// Advance past one line break (`\n`, `\r`, or `\r\n`).
    #[inline]
    pub(crate) fn bump_break(&mut self) {
        if self.peek() == b'\r' && self.peek_nth(1_usize) == b'\n' {
            self.pos = self.pos.saturating_add(1_usize);
        }
        self.pos = self.pos.saturating_add(1_usize);
        self.col = 0_usize;
        self.line = self.line.saturating_add(1_usize);
        self.leading_whitespace = YamlLineLead::WhitespaceOnly;
    }

    /// Advance past one line break, re-enabling simple keys in block context.
    #[inline]
    pub(crate) fn bump_break_in_stream(&mut self) {
        self.bump_break();
        if self.flow_level == 0_usize {
            self.simple_key_allowed = YamlSimpleKeyAllowance::Allowed;
        }
    }

    /// Advance past a UTF-8 BOM without incrementing `col`.
    #[inline]
    pub(crate) fn bump_bom(&mut self) {
        self.pos = self.pos.saturating_add(BOM_BYTES.len());
    }

    /// Bulk-consume a run of ASCII `' '` bytes without clearing `leading_whitespace`.
    #[inline]
    pub(crate) fn bump_space_run(&mut self) {
        let start = self.pos;
        while let Some(&b' ') = self.src.get(self.pos) {
            self.pos = self.pos.saturating_add(1_usize);
        }
        let count = self.pos.saturating_sub(start);
        self.col = self.col.saturating_add(count);
    }

    /// Bulk-consume at most `max_spaces` ASCII `' '` bytes (for block scalar indentation).
    #[inline]
    pub(crate) fn bump_bounded_spaces(&mut self, max_spaces: usize) {
        let limit = self.pos.saturating_add(max_spaces).min(self.src.len());
        let start = self.pos;
        while self.pos < limit && self.src.get(self.pos) == Some(&b' ') {
            self.pos = self.pos.saturating_add(1_usize);
        }
        let count = self.pos.saturating_sub(start);
        self.col = self.col.saturating_add(count);
    }

    /// Bulk-consume non-break bytes belonging to `class`.
    #[inline]
    pub(crate) fn bump_class(&mut self, class: YamlByteClass) {
        let start = self.pos;
        let mut idx = start;
        while let Some(&byte) = self.src.get(idx) {
            if matches_byte_class(byte, class) == YamlMatch::Unmatched {
                break;
            }
            idx = idx.saturating_add(1_usize);
        }
        if idx > start
            && let Some(slice) = self.src.get(start..idx)
        {
            self.col = self.col.saturating_add(char_count(slice));
            self.pos = idx;
            self.leading_whitespace = YamlLineLead::HasContent;
        }
    }

    /// Bulk-consume one plain-scalar non-blank run in O(run length).
    #[inline]
    pub(crate) fn bump_plain_run(&mut self, flow: YamlFlowContext) {
        let start = self.pos;
        let mut idx = start;
        while let Some(&byte) = self.src.get(idx) {
            let next = match self.src.get(idx.saturating_add(1_usize)) {
                Some(&next_byte) => next_byte,
                None => EOF_BYTE,
            };
            if is_blank_or_breakz(byte) == YamlMatch::Matched
                || ends_plain_scalar(byte, next, flow) == YamlMatch::Matched
            {
                break;
            }
            idx = idx.saturating_add(1_usize);
        }
        if idx > start
            && let Some(slice) = self.src.get(start..idx)
        {
            self.col = self.col.saturating_add(char_count(slice));
            self.pos = idx;
            self.leading_whitespace = YamlLineLead::HasContent;
        }
    }

    /// Whether the current position starts with a UTF-8 BOM.
    #[inline]
    pub(crate) fn next_is_bom(&self) -> YamlMatch {
        if let Some(tail) = self.src.get(self.pos..)
            && tail.starts_with(BOM_BYTES)
        {
            YamlMatch::Matched
        } else {
            YamlMatch::Unmatched
        }
    }

    /// Whether the current position starts with `---` followed by blank/break/EOF.
    #[inline]
    pub(crate) fn next_is_document_start(&self) -> YamlMatch {
        if let Some(tail) = self.src.get(self.pos..)
            && tail.starts_with(b"---")
            && is_blank_or_breakz(self.peek_nth(3_usize)) == YamlMatch::Matched
        {
            YamlMatch::Matched
        } else {
            YamlMatch::Unmatched
        }
    }

    /// Whether the current position starts with `...` followed by blank/break/EOF.
    #[inline]
    pub(crate) fn next_is_document_end(&self) -> YamlMatch {
        if let Some(tail) = self.src.get(self.pos..)
            && tail.starts_with(b"...")
            && is_blank_or_breakz(self.peek_nth(3_usize)) == YamlMatch::Matched
        {
            YamlMatch::Matched
        } else {
            YamlMatch::Unmatched
        }
    }

    /// Whether the current position starts with `---` or `...`.
    #[inline]
    pub(crate) fn next_is_document_indicator(&self) -> YamlMatch {
        if self.next_is_document_start() == YamlMatch::Matched
            || self.next_is_document_end() == YamlMatch::Matched
        {
            YamlMatch::Matched
        } else {
            YamlMatch::Unmatched
        }
    }

    /// Whether the scanner is inside at least one block indentation frame.
    #[inline]
    pub(crate) const fn is_within_block(&self) -> YamlMatch {
        if self.buf.indents.is_empty() {
            YamlMatch::Unmatched
        } else {
            YamlMatch::Matched
        }
    }

    /// Insert `token` at `index` inside `self.buf.tokens` (O(1) at front or back).
    #[inline]
    pub(crate) fn insert_token(&mut self, index: usize, token: YamlScanToken) {
        if index == 0_usize {
            self.buf.tokens.push_front(token);
        } else if index >= self.buf.tokens.len() {
            self.buf.tokens.push_back(token);
        } else {
            self.buf.tokens.insert(index, token);
        }
    }

    /// Push a block indentation level and synthesize `kind` when `self.indent < col`.
    pub(crate) fn roll_indent(
        &mut self,
        col: usize,
        insert_at: YamlInsertAtToken,
        kind: YamlScanTokenKind,
        at: usize,
    ) -> Result<(), YamlScanFailure> {
        if self.flow_level > 0_usize {
            return Ok(());
        }
        if indent_le_col(self.indent, col) == YamlMatch::Matched
            && let Some(last) = self.buf.indents.last()
            && last.policy == YamlBlockEndPolicy::NoBlockEnd
            && let Some(popped) = self.buf.indents.pop()
        {
            self.indent = popped.prev;
        }
        if indent_lt_col(self.indent, col) == YamlMatch::Matched {
            self.buf.indents.push(YamlIndentEntry {
                prev: self.indent,
                policy: YamlBlockEndPolicy::EmitBlockEnd,
            });
            self.indent = YamlIndentLevel::Col(col);
            let tok = make_synthesized(kind, at)?;
            match insert_at {
                YamlInsertAtToken::At(token_number) => {
                    let offset = token_number.saturating_sub(self.tokens_parsed);
                    self.insert_token(offset, tok);
                }
                YamlInsertAtToken::Back => self.buf.tokens.push_back(tok),
            }
        }
        Ok(())
    }

    /// Pop block indentation levels strictly greater than `target` and synthesize `BlockEnd`s.
    pub(crate) fn unroll_indent(&mut self, target: YamlIndentLevel) -> Result<(), YamlScanFailure> {
        if self.flow_level > 0_usize {
            return Ok(());
        }
        while indent_gt(self.indent, target) == YamlMatch::Matched {
            let Some(entry) = self.buf.indents.pop() else {
                break;
            };
            self.indent = entry.prev;
            if entry.policy == YamlBlockEndPolicy::EmitBlockEnd {
                let tok = make_synthesized(YamlScanTokenKind::BlockEnd, self.pos)?;
                self.buf.tokens.push_back(tok);
            }
        }
        Ok(())
    }

    /// Push a one-column non-block continuation indent if inside a block collection.
    #[inline]
    pub(crate) fn roll_one_col_indent(&mut self) {
        if self.flow_level == 0_usize
            && let Some(last) = self.buf.indents.last()
            && last.policy == YamlBlockEndPolicy::EmitBlockEnd
        {
            self.buf.indents.push(YamlIndentEntry {
                prev: self.indent,
                policy: YamlBlockEndPolicy::NoBlockEnd,
            });
            self.indent = YamlIndentLevel::Col(indent_plus_one(self.indent));
        }
    }

    /// Pop any temporary non-block continuation indents created by [`Self::roll_one_col_indent`].
    #[inline]
    pub(crate) fn unroll_non_block_indents(&mut self) {
        while let Some(last) = self.buf.indents.last() {
            if last.policy != YamlBlockEndPolicy::NoBlockEnd {
                break;
            }
            if let Some(popped) = self.buf.indents.pop() {
                self.indent = popped.prev;
            }
        }
    }

    /// Record the next queued token as a candidate simple key at the current flow level.
    #[inline]
    pub(crate) fn save_simple_key(&mut self) {
        if self.simple_key_allowed != YamlSimpleKeyAllowance::Allowed {
            return;
        }
        let level = self.buf.simple_keys.len().saturating_sub(1_usize);
        let at_block_col = match self.indent {
            YamlIndentLevel::Root => YamlMatch::Unmatched,
            YamlIndentLevel::Col(ind) => {
                if ind == self.col {
                    YamlMatch::Matched
                } else {
                    YamlMatch::Unmatched
                }
            }
        };
        let top_is_block = match self.buf.indents.last() {
            Some(entry) if entry.policy == YamlBlockEndPolicy::EmitBlockEnd => YamlMatch::Matched,
            Some(_) | None => YamlMatch::Unmatched,
        };
        let state = if self.flow_level == 0_usize
            && at_block_col == YamlMatch::Matched
            && top_is_block == YamlMatch::Matched
        {
            YamlSimpleKeyState::Required
        } else {
            YamlSimpleKeyState::Optional
        };
        let sk = YamlSimpleKey {
            state,
            token_number: self.tokens_parsed.saturating_add(self.buf.tokens.len()),
            pos: self.pos,
            line: self.line,
            col: self.col,
        };
        if let Some(slot) = self.buf.simple_keys.get_mut(level) {
            *slot = sk;
            if self.buf.active_simple_keys.last() != Some(&level) {
                self.buf.active_simple_keys.push(level);
            }
        }
    }

    /// Clear the active simple key at the top flow level, erroring if it was required.
    #[inline]
    pub(crate) fn remove_simple_key(&mut self) -> Result<(), YamlScanFailure> {
        let level = self.buf.simple_keys.len().saturating_sub(1_usize);
        if let Some(slot) = self.buf.simple_keys.get_mut(level) {
            if slot.state == YamlSimpleKeyState::Required {
                let err_pos = slot.pos;
                return Err(self.syntax_error(err_pos));
            }
            slot.state = YamlSimpleKeyState::Inactive;
        }
        if self.buf.active_simple_keys.last() == Some(&level)
            && self.buf.active_simple_keys.pop().is_none()
        {
            return Ok(());
        }
        Ok(())
    }

    /// Clear the top simple key unconditionally after consuming it for `:`.
    #[inline]
    pub(crate) fn consume_top_simple_key(&mut self) {
        let level = self.buf.simple_keys.len().saturating_sub(1_usize);
        if let Some(slot) = self.buf.simple_keys.get_mut(level) {
            slot.state = YamlSimpleKeyState::Inactive;
        }
        if self.buf.active_simple_keys.last() == Some(&level)
            && self.buf.active_simple_keys.pop().is_none()
        {
            // Popped active simple-key level.
        }
    }

    /// Expire the block-context simple key (level 0) in O(1) when crossing a line or 1024 bytes.
    #[inline]
    pub(crate) fn stale_simple_keys(&mut self) -> Result<(), YamlScanFailure> {
        if self.flow_level > 0_usize {
            return Ok(());
        }
        if let Some(slot) = self.buf.simple_keys.first_mut()
            && slot.state != YamlSimpleKeyState::Inactive
            && (slot.line < self.line || slot.pos.saturating_add(MAX_SIMPLE_KEY_BYTES) < self.pos)
        {
            if slot.state == YamlSimpleKeyState::Required {
                let err_pos = slot.pos;
                return Err(self.syntax_error(err_pos));
            }
            slot.state = YamlSimpleKeyState::Inactive;
            self.buf.active_simple_keys.clear();
            if self.buf.active_simple_keys.capacity() > RETAIN_SCAN_STACK_CAP {
                self.buf.active_simple_keys.shrink_to(RETAIN_SCAN_STACK_CAP);
            }
        }
        Ok(())
    }

    /// Enter one deeper flow collection nesting level.
    #[inline]
    pub(crate) fn increase_flow_level(&mut self) -> Result<(), YamlScanFailure> {
        self.buf.simple_keys.push(inactive_simple_key());
        let Some(next) = self.flow_level.checked_add(1_usize) else {
            return Err(self.syntax_error(self.pos));
        };
        self.flow_level = next;
        Ok(())
    }

    /// Exit one flow collection nesting level.
    #[inline]
    pub(crate) fn decrease_flow_level(&mut self) {
        if self.flow_level > 0_usize {
            let level = self.buf.simple_keys.len().saturating_sub(1_usize);
            self.flow_level = self.flow_level.saturating_sub(1_usize);
            if self.buf.simple_keys.pop().is_none() {
                return;
            }
            if self.buf.active_simple_keys.last() == Some(&level)
                && self.buf.active_simple_keys.pop().is_none()
            {
                // Popped active simple-key level.
            }
        }
    }
}
