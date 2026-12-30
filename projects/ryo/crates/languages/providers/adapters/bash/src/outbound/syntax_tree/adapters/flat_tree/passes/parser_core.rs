//! Core Bash parser state, checked draft arena operations, cursor helpers, and pure lexical predicates.

use super::super::constants::{HEX_LOWER_BYTES, HEX_UPPER_BYTES, NONE_NODE, TOK_DOUBLE_RBRACKET};
use super::super::schemas;
use super::super::types::{
    BashAsciiByte, BashBytePos, BashBytes, BashTextSlice, ByteLen, CommentSpan, DraftNode,
    FlatToken, ItemCount, LeafToken, NodeIdx, OpToken, ParseFailure, SliceIdx, SourcePos,
    SourceText,
};
use super::parser_frames::{ParseFrame, WordContext};
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use crate::settings::BashVersion;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSignificance};
use ryo_language::{ByteSpan, Flag, Offset};

/// Pending here-document queued on the current line until the next unquoted newline.
#[derive(Clone, Copy, Debug)]
pub(super) struct PendingHeredoc {
    /// Draft index of the owning `Node::HeredocRedirect`.
    pub(super) redir_node: NodeIdx,
    /// Start byte offset of delimiter text in source.
    pub(super) delim_start: BashBytePos,
    /// End byte offset of raw delimiter word in source.
    pub(super) delim_end: BashBytePos,
    /// Whether `<<-` tab stripping is enabled.
    pub(super) strip_tabs: Flag,
    /// Whether the delimiter was quoted or backslash-escaped.
    pub(super) quoted: Flag,
}

/// Strictly iterative Bash parser writing directly into reusable worker-local draft storage.
pub(super) struct BashParser<'src, 'buf> {
    /// Validated UTF-8 source text.
    pub(super) source: SourceText<'src>,
    /// Active source byte slice (sliced to `body_end` while parsing an unquoted here-document).
    pub(super) bytes: BashBytes<'src>,
    /// Current byte offset inside `bytes`.
    pub(super) pos: SourcePos,
    /// Target GNU Bash grammar version controlling version-gated syntax acceptance.
    pub(super) version: BashVersion,
    /// Reusable linked draft AST node arena.
    pub(super) draft: &'buf mut Vec<DraftNode>,
    /// Reusable direct lexical token buffer in source byte order.
    pub(super) tokens: &'buf mut Vec<FlatToken>,
    /// Reusable `#` comment span buffer in source byte order.
    pub(super) comment_spans: &'buf mut Vec<CommentSpan>,
    /// Reusable explicit iterative continuation frame stack.
    pub(super) frames: &'buf mut Vec<ParseFrame>,
    /// Explicit completed-node result stack.
    pub(super) values: Vec<NodeIdx>,
    /// FIFO queue of here-documents awaiting body scan at the next newline (sliced by `heredoc_floor`).
    pub(super) heredocs: Vec<PendingHeredoc>,
    /// Active floor index in `heredocs` isolating nested heredocs inside unquoted heredoc bodies.
    pub(super) heredoc_floor: SliceIdx,
    /// Exact lexical token-kind bitset accumulated during parsing and flattening.
    pub(super) token_kinds: KindMask,
    /// Memoized end offset of contiguous `(` run already proven to be subshells.
    pub(super) non_arith_paren_until: SourcePos,
    /// Active backtick command-substitution nesting depth.
    pub(super) backtick_depth: ItemCount,
    /// Sticky invariant failure flag.
    pub(super) invariant_broken: Flag,
}

/// Active mode for single-loop whitespace, comment, and newline skipping.
#[derive(Clone, Copy, PartialEq, Eq)]
enum WsSkipMode {
    /// Skipping horizontal whitespace, line continuations, and newlines.
    Space,
    /// Scanning a `# ...` comment until `\n` or `\r`.
    Comment {
        /// Inclusive byte start of the `#` comment.
        start: BashBytePos,
    },
}

impl<'src> BashParser<'src, '_> {
    /// Current byte offset as `BashBytePos`.
    #[inline]
    pub(super) fn pos_byte(&self) -> BashBytePos {
        schemas::to_byte_pos(self.pos.0)
    }

    /// Build a `ParseFailure::Syntax` at the current byte position.
    #[inline]
    pub(super) fn syntax_err_here(&self) -> ParseFailure {
        let start = self.pos_byte();
        let end = if self.pos.0 < self.bytes.0.len() {
            let mut next = self.pos.0.saturating_add(1_usize);
            while next < self.bytes.0.len() && !self.source.0.is_char_boundary(next) {
                next = next.saturating_add(1_usize);
            }
            schemas::to_byte_pos(next)
        } else {
            start
        };
        ParseFailure::Syntax(ByteSpan {
            start: Offset::from(start.0),
            end: Offset::from(end.0),
        })
    }

    /// Build a `ParseFailure::Syntax` covering `start..end`.
    #[inline]
    pub(super) const fn syntax_err_span(start: BashBytePos, end: BashBytePos) -> ParseFailure {
        ParseFailure::Syntax(ByteSpan {
            start: Offset(start.0),
            end: Offset(end.0),
        })
    }

    /// Read byte at absolute `pos` inside `self.bytes`, returning `0` past EOF.
    #[inline]
    pub(super) fn byte_at(&self, pos: SourcePos) -> BashAsciiByte {
        match self.bytes.0.get(pos.0) {
            Some(&byte) => BashAsciiByte(byte),
            None => BashAsciiByte(0_u8),
        }
    }

    /// Peek byte at `self.pos`.
    #[inline]
    pub(super) fn peek(&self) -> BashAsciiByte {
        self.byte_at(self.pos)
    }

    /// Peek byte at `self.pos + offset`.
    #[inline]
    pub(super) fn peek_at(&self, offset: ByteLen) -> BashAsciiByte {
        self.byte_at(SourcePos(self.pos.0.saturating_add(offset.0)))
    }

    /// Test whether remaining input starts with `needle`.
    #[inline]
    pub(super) fn starts_with(&self, needle: BashBytes<'_>) -> Flag {
        if self
            .bytes
            .0
            .get(self.pos.0..)
            .is_some_and(|rest| rest.starts_with(needle.0))
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Test whether cursor has reached end of the active byte slice.
    #[inline]
    pub(super) fn at_eof(&self) -> Flag {
        if self.pos.0 >= self.bytes.0.len() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether the active here-document queue has at least one pending entry.
    #[inline]
    pub(super) fn has_pending_heredocs(&self) -> Flag {
        if self.heredocs.len() > self.heredoc_floor.0 {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Checked UTF-8 source slice lookup, tripping `invariant_broken` on invalid bounds.
    #[inline]
    pub(super) fn source_slice(
        &mut self,
        start: SourcePos,
        end: SourcePos,
    ) -> Result<BashTextSlice<'src>, ParseFailure> {
        if let Some(slice) = self.source.0.get(start.0..end.0) {
            Ok(BashTextSlice(slice))
        } else {
            self.invariant_broken = Flag::Raised;
            Err(ParseFailure::Library)
        }
    }

    /// Checked byte slice lookup inside `self.bytes`, tripping `invariant_broken` on invalid bounds.
    #[inline]
    pub(super) fn byte_slice(
        &mut self,
        start: SourcePos,
        end: SourcePos,
    ) -> Result<BashBytes<'src>, ParseFailure> {
        if let Some(slice) = self.bytes.0.get(start.0..end.0) {
            Ok(BashBytes(slice))
        } else {
            self.invariant_broken = Flag::Raised;
            Err(ParseFailure::Library)
        }
    }

    /// Pop a completed draft node index from `self.values`, failing loudly on empty stack.
    #[inline]
    pub(super) fn pop_value(&mut self) -> Result<NodeIdx, ParseFailure> {
        if let Some(idx) = self.values.pop() {
            Ok(idx)
        } else {
            self.invariant_broken = Flag::Raised;
            Err(ParseFailure::Library)
        }
    }

    /// Allocate a new `DraftNode` in `self.draft` and return its checked index.
    #[inline]
    pub(super) fn alloc_node(
        &mut self,
        kind: Node,
        start: BashBytePos,
        end: BashBytePos,
    ) -> Result<NodeIdx, ParseFailure> {
        let Ok(raw_idx) = u32::try_from(self.draft.len()) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        if let LeafToken::Present(tok_bits) = schemas::leaf_token(kind) {
            self.token_kinds.extend([tok_bits]);
        }
        self.draft.push(DraftNode {
            start,
            end,
            first_child: NONE_NODE,
            last_child: NONE_NODE,
            next_sibling: NONE_NODE,
            kind,
            field: Field::None,
            op: OpToken::Absent,
        });
        Ok(NodeIdx(raw_idx))
    }

    /// Append `child` as the last child of `parent` with incoming `field`.
    #[inline]
    pub(super) fn append_child(
        &mut self,
        parent: NodeIdx,
        child: NodeIdx,
        field: Field,
    ) -> Result<(), ParseFailure> {
        let Some(cnode) = self.draft.get_mut(schemas::u32_to_usize(child.0)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        cnode.field = field;
        cnode.next_sibling = NONE_NODE;
        let Some(pnode) = self.draft.get(schemas::u32_to_usize(parent.0)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        let prev_last = pnode.last_child;
        if prev_last == NONE_NODE {
            let Some(pnode_mut) = self.draft.get_mut(schemas::u32_to_usize(parent.0)) else {
                self.invariant_broken = Flag::Raised;
                return Err(ParseFailure::Library);
            };
            pnode_mut.first_child = child;
            pnode_mut.last_child = child;
        } else {
            let Some(prev) = self.draft.get_mut(schemas::u32_to_usize(prev_last.0)) else {
                self.invariant_broken = Flag::Raised;
                return Err(ParseFailure::Library);
            };
            prev.next_sibling = child;
            let Some(pnode_mut) = self.draft.get_mut(schemas::u32_to_usize(parent.0)) else {
                self.invariant_broken = Flag::Raised;
                return Err(ParseFailure::Library);
            };
            pnode_mut.last_child = child;
        }
        Ok(())
    }

    /// Read a checked copy of draft node `idx`.
    #[inline]
    pub(super) fn draft_node(&mut self, idx: NodeIdx) -> Result<DraftNode, ParseFailure> {
        if let Some(&node) = self.draft.get(schemas::u32_to_usize(idx.0)) {
            Ok(node)
        } else {
            self.invariant_broken = Flag::Raised;
            Err(ParseFailure::Library)
        }
    }

    /// Read start byte offset of draft node `idx`.
    #[inline]
    pub(super) fn node_start(&mut self, idx: NodeIdx) -> Result<BashBytePos, ParseFailure> {
        self.draft_node(idx).map(|node| node.start)
    }

    /// Read exclusive end byte offset of draft node `idx`.
    #[inline]
    pub(super) fn node_end(&mut self, idx: NodeIdx) -> Result<BashBytePos, ParseFailure> {
        self.draft_node(idx).map(|node| node.end)
    }

    /// Update the exclusive end byte offset of draft node `idx`.
    #[inline]
    pub(super) fn set_end(&mut self, idx: NodeIdx, end: BashBytePos) -> Result<(), ParseFailure> {
        let Some(node) = self.draft.get_mut(schemas::u32_to_usize(idx.0)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        node.end = node.end.max(end);
        Ok(())
    }

    /// Update the `kind` of draft node `idx`.
    #[inline]
    pub(super) fn set_kind(&mut self, idx: NodeIdx, kind: Node) -> Result<(), ParseFailure> {
        let Some(node) = self.draft.get_mut(schemas::u32_to_usize(idx.0)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        node.kind = kind;
        Ok(())
    }

    /// Set the direct operator descriptor on draft node `idx`.
    #[inline]
    pub(super) fn set_op(&mut self, idx: NodeIdx, op: OpToken) -> Result<(), ParseFailure> {
        let Some(node) = self.draft.get_mut(schemas::u32_to_usize(idx.0)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        node.op = op;
        Ok(())
    }

    /// Emit a direct significant lexical token into `self.tokens` and update `self.token_kinds`.
    #[inline]
    pub(super) fn emit_tok(
        &mut self,
        kind: Token,
        field: Field,
        start: BashBytePos,
        end: BashBytePos,
    ) {
        let bits = syntax_types::kind_bits(Kind::Token(kind));
        self.token_kinds.extend([bits]);
        self.tokens.push(FlatToken {
            start,
            end,
            kind,
            field,
            significance: TokenSignificance::Significant,
        });
    }

    /// Record a `# ...` comment span and corresponding trivia `FlatToken`.
    pub(super) fn record_comment_span(&mut self, start: BashBytePos, end: BashBytePos) {
        self.comment_spans.push(CommentSpan { start, end });
        let bits = syntax_types::kind_bits(Kind::Token(Token::Comment));
        self.token_kinds.extend([bits]);
        self.tokens.push(FlatToken {
            start,
            end,
            kind: Token::Comment,
            field: Field::None,
            significance: TokenSignificance::Trivia,
        });
    }

    /// Scan and record a `# ...` comment at `self.pos`.
    pub(super) fn scan_comment(&mut self) {
        let start = self.pos_byte();
        while self.pos.0 < self.bytes.0.len() && !matches!(self.peek().0, b'\n' | b'\r') {
            self.pos.0 = self.pos.0.saturating_add(1_usize);
        }
        let end = self.pos_byte();
        self.record_comment_span(start, end);
    }

    /// Skip horizontal spaces/tabs and backslash-newline line continuations (not `\n` or `#`).
    pub(super) fn skip_hspace(&mut self) {
        loop {
            match self.peek().0 {
                b' ' | b'\t' | b'\r' | b'\x0c' | b'\x0b' => {
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                }
                b'\\' if self.peek_at(ByteLen(1_usize)).0 == b'\n' => {
                    self.pos.0 = self.pos.0.saturating_add(2_usize);
                }
                b'\\'
                    if self.peek_at(ByteLen(1_usize)).0 == b'\r'
                        && self.peek_at(ByteLen(2_usize)).0 == b'\n' =>
                {
                    self.pos.0 = self.pos.0.saturating_add(3_usize);
                }
                _ => break,
            }
        }
    }

    /// Skip horizontal spaces, comments, and newlines in a single flat loop, pausing after `\n` if heredocs are pending.
    pub(super) fn skip_ws_and_newlines_or_pause(&mut self) -> Flag {
        let mut mode = WsSkipMode::Space;
        loop {
            match mode {
                WsSkipMode::Space => match self.peek().0 {
                    b' ' | b'\t' | b'\r' | b'\x0c' | b'\x0b' => {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    }
                    b'\\' if self.peek_at(ByteLen(1_usize)).0 == b'\n' => {
                        self.pos.0 = self.pos.0.saturating_add(2_usize);
                    }
                    b'\\'
                        if self.peek_at(ByteLen(1_usize)).0 == b'\r'
                            && self.peek_at(ByteLen(2_usize)).0 == b'\n' =>
                    {
                        self.pos.0 = self.pos.0.saturating_add(3_usize);
                    }
                    b'#' => {
                        mode = WsSkipMode::Comment {
                            start: self.pos_byte(),
                        };
                    }
                    b'\n' => {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                        if self.has_pending_heredocs() == Flag::Raised {
                            return Flag::Raised;
                        }
                    }
                    _ => return Flag::Lowered,
                },
                WsSkipMode::Comment { start } => {
                    if self.pos.0 < self.bytes.0.len() && !matches!(self.peek().0, b'\n' | b'\r') {
                        self.pos.0 = self.pos.0.saturating_add(1_usize);
                    } else {
                        let end = self.pos_byte();
                        self.record_comment_span(start, end);
                        mode = WsSkipMode::Space;
                    }
                }
            }
        }
    }

    /// Skip horizontal whitespace and trailing comment on the current line without consuming `\n`.
    pub(super) fn skip_hspace_and_comment(&mut self) {
        self.skip_hspace();
        if self.peek().0 == b'#' {
            self.scan_comment();
        }
    }

    /// Test whether `kw` appears at `self.pos` as a complete reserved word.
    pub(super) fn peek_keyword(&self, kw: BashBytes<'_>) -> Flag {
        if self.starts_with(kw) == Flag::Lowered {
            return Flag::Lowered;
        }
        let next = self.peek_at(ByteLen(kw.0.len()));
        if next.0 == 0_u8 || is_kw_boundary(next) == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Consume `kw` and emit `tok` if `peek_keyword(kw)` is raised.
    pub(super) fn eat_keyword(&mut self, kw: BashBytes<'_>, tok: Token) -> Flag {
        if self.peek_keyword(kw) == Flag::Lowered {
            return Flag::Lowered;
        }
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(kw.0.len());
        let end = self.pos_byte();
        self.emit_tok(tok, Field::None, start, end);
        Flag::Raised
    }

    /// Check if optional horizontal space + `(` + optional space + `)` follows `self.pos + offset`.
    pub(super) fn is_func_def_after(&self, offset: ByteLen) -> Flag {
        let mut scan = self.pos.0.saturating_add(offset.0);
        while matches!(self.bytes.0.get(scan), Some(b' ' | b'\t')) {
            scan = scan.saturating_add(1_usize);
        }
        if self.bytes.0.get(scan) != Some(&b'(') {
            return Flag::Lowered;
        }
        scan = scan.saturating_add(1_usize);
        while matches!(self.bytes.0.get(scan), Some(b' ' | b'\t')) {
            scan = scan.saturating_add(1_usize);
        }
        if self.bytes.0.get(scan) == Some(&b')') {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether `self.pos` terminates an unquoted Bash word in `context`.
    pub(super) fn at_word_end(&self, context: WordContext) -> Flag {
        if self.at_eof() == Flag::Raised {
            return Flag::Raised;
        }
        let byte = self.peek().0;
        if self.backtick_depth.0 > 0_u32 && byte == b'`' {
            return Flag::Raised;
        }
        if context == WordContext::SubscriptKey {
            return if byte == b']' {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        }
        if matches!(
            context,
            WordContext::ExpansionVal | WordContext::ExpansionRep
        ) {
            return if byte == b'}' {
                Flag::Raised
            } else {
                Flag::Lowered
            };
        }
        if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
            return Flag::Raised;
        }
        match context {
            WordContext::ExpansionVal | WordContext::ExpansionRep | WordContext::SubscriptKey => {
                Flag::Lowered
            }
            WordContext::CasePattern => {
                if matches!(byte, b')' | b'|' | b';' | b'&') {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            WordContext::SingleTest => {
                if matches!(byte, b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>') {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            WordContext::DoubleTest => {
                if matches!(byte, b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>')
                    || self.starts_with(TOK_DOUBLE_RBRACKET) == Flag::Raised
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            WordContext::ArrayElem => {
                if matches!(byte, b')' | b';' | b'&' | b'|' | b'<' | b'>') {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            WordContext::Normal | WordContext::AssignRhs => {
                if matches!(byte, b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>') {
                    if (byte == b'<' || byte == b'>') && self.peek_at(ByteLen(1_usize)).0 == b'(' {
                        return Flag::Lowered;
                    }
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
        }
    }

    /// Test whether `self` sits on a redirection operator (optional leading fd digits + `<`/`>`/`&>`).
    pub(super) fn is_redirect_start(&self) -> Flag {
        let byte = self.peek().0;
        if byte == b'<' || byte == b'>' {
            if self.peek_at(ByteLen(1_usize)).0 == b'(' {
                return Flag::Lowered;
            }
            return Flag::Raised;
        }
        if byte == b'&' && self.peek_at(ByteLen(1_usize)).0 == b'>' {
            return Flag::Raised;
        }
        if byte.is_ascii_digit() {
            let mut scan = self.pos.0;
            while scan < self.bytes.0.len() && self.byte_at(SourcePos(scan)).0.is_ascii_digit() {
                scan = scan.saturating_add(1_usize);
            }
            let after = self.byte_at(SourcePos(scan)).0;
            if (after == b'<' || after == b'>')
                && self.bytes.0.get(scan.saturating_add(1_usize)) != Some(&b'(')
            {
                return Flag::Raised;
            }
        }
        Flag::Lowered
    }
}

/// Whether `byte` can terminate a Bash reserved keyword.
#[inline]
pub(super) const fn is_kw_boundary(byte: BashAsciiByte) -> Flag {
    if matches!(
        byte.0,
        b' ' | b'\t' | b'\n' | b'\r' | b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>' | b'`' | b'#'
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `byte` is valid as the first character of a Bash identifier (`[A-Za-z_]`).
#[inline]
pub(super) const fn is_ident_start(byte: BashAsciiByte) -> Flag {
    if byte.0.is_ascii_alphabetic() || byte.0 == b'_' {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `byte` is valid as a continuation character of a Bash identifier (`[A-Za-z0-9_]`).
#[inline]
pub(super) const fn is_ident_cont(byte: BashAsciiByte) -> Flag {
    if byte.0.is_ascii_alphanumeric() || byte.0 == b'_' {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `byte` is a Bash special variable name (`?`, `@`, `*`, `#`, `-`, `$`, `!`, `0`..`9`).
#[inline]
pub(super) const fn is_special_var(byte: BashAsciiByte) -> Flag {
    if matches!(
        byte.0,
        b'?' | b'@' | b'*' | b'#' | b'-' | b'$' | b'!' | b'0'..=b'9'
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `next` following `$` inside `"..."` or an unquoted here-document initiates an expansion.
#[inline]
pub(super) const fn starts_double_string_interp(next: BashAsciiByte) -> Flag {
    if next.0 == b'{'
        || next.0 == b'('
        || next.0 == b'['
        || next.0 == b'`'
        || matches!(is_ident_start(next), Flag::Raised)
        || matches!(is_special_var(next), Flag::Raised)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `text` matches a Bash numeric literal (`-?(0x|0X)?[0-9]+(#[0-9A-Za-z@_]+)?`).
pub(super) fn is_bash_number(text: BashTextSlice<'_>) -> Flag {
    let bytes = text.0.as_bytes();
    let rest = if bytes.first() == Some(&b'-') {
        match bytes.get(1_usize..) {
            Some(tail) => tail,
            None => return Flag::Lowered,
        }
    } else {
        bytes
    };
    if rest.is_empty() {
        return Flag::Lowered;
    }
    if let Some(hex) = rest
        .strip_prefix(HEX_LOWER_BYTES)
        .or_else(|| rest.strip_prefix(HEX_UPPER_BYTES))
    {
        if !hex.is_empty() && hex.iter().all(u8::is_ascii_hexdigit) {
            return Flag::Raised;
        }
        return Flag::Lowered;
    }
    let mut idx = 0_usize;
    while let Some(&byte) = rest.get(idx) {
        if !byte.is_ascii_digit() {
            break;
        }
        idx = idx.saturating_add(1_usize);
    }
    if idx == 0_usize {
        return Flag::Lowered;
    }
    if idx == rest.len() {
        return Flag::Raised;
    }
    if rest.get(idx) == Some(&b'#') {
        let Some(digits) = rest.get(idx.saturating_add(1_usize)..) else {
            return Flag::Lowered;
        };
        if !digits.is_empty()
            && digits
                .iter()
                .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'@' || byte == b'_')
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}
