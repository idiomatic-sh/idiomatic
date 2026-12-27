//! Pure-Rust strictly iterative O(1)-stack Bash parser core and checked draft arena.

use super::super::constants::NONE_NODE;
use super::super::schemas;
use super::super::types::{
    CommentSpan, DraftNode, FlatToken, FlatTreeStorage, LeafToken, OpToken, ParseFailure,
};
use super::flatten;
use super::parser_frames::{CmdFrame, ParseFrame, StmtListReq, StmtStop};
use super::{parser_arith, parser_cmd, parser_compound, parser_cond, parser_word};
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
    pub(super) redir_node: u32,
    /// Start byte offset of delimiter text in source.
    pub(super) delim_start: u32,
    /// End byte offset of raw delimiter word in source.
    pub(super) delim_end: u32,
    /// Whether `<<-` tab stripping is enabled.
    pub(super) strip_tabs: Flag,
    /// Whether the delimiter was quoted or backslash-escaped.
    pub(super) quoted: Flag,
}

/// Strictly iterative Bash parser writing directly into reusable worker-local draft storage.
pub(super) struct BashParser<'src, 'buf> {
    /// Validated UTF-8 source text.
    pub(super) source: &'src str,
    /// Active source byte slice (sliced to `body_end` while parsing an unquoted here-document).
    pub(super) bytes: &'src [u8],
    /// Current byte offset inside `bytes`.
    pub(super) pos: usize,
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
    pub(super) values: Vec<u32>,
    /// FIFO queue of here-documents awaiting body scan at the next newline (sliced by `heredoc_floor`).
    pub(super) heredocs: Vec<PendingHeredoc>,
    /// Active floor index in `heredocs` isolating nested heredocs inside unquoted heredoc bodies.
    pub(super) heredoc_floor: usize,
    /// Exact lexical token-kind bitset accumulated during parsing and flattening.
    pub(super) token_kinds: KindMask,
    /// Memoized end offset of contiguous `(` run already proven to be subshells.
    pub(super) non_arith_paren_until: usize,
    /// Active backtick command-substitution nesting depth.
    pub(super) backtick_depth: u32,
    /// Sticky invariant failure flag.
    pub(super) invariant_broken: Flag,
}

/// Parse `source` directly into `storage.nodes`, `storage.tokens`, and `storage.comment_spans`.
pub(in super::super) fn parse_into(
    source: &str,
    version: BashVersion,
    storage: &mut FlatTreeStorage,
) -> Result<KindMask, ParseFailure> {
    if u32::try_from(source.len()).is_err() {
        return Err(ParseFailure::Library);
    }
    let src_len = schemas::to_offset(source.len());
    let est_nodes = (source.len() / 12_usize).max(16_usize);
    if storage.draft.capacity() < est_nodes {
        storage.draft.reserve(est_nodes);
    }
    if storage.frames.capacity() < 64_usize {
        storage.frames.reserve(64_usize);
    }

    let (root_draft, token_kinds) = {
        let mut parser = BashParser {
            source,
            bytes: source.as_bytes(),
            pos: 0_usize,
            version,
            draft: &mut storage.draft,
            tokens: &mut storage.tokens,
            comment_spans: &mut storage.comment_spans,
            frames: &mut storage.frames,
            values: Vec::with_capacity(32_usize),
            heredocs: Vec::new(),
            heredoc_floor: 0_usize,
            token_kinds: KindMask::EMPTY,
            non_arith_paren_until: 0_usize,
            backtick_depth: 0_u32,
            invariant_broken: Flag::Lowered,
        };
        let root = parser.alloc_node(Node::Program, 0_u32, u32::from(src_len))?;
        parser.frames.push(ParseFrame::Cmd(CmdFrame::FlushHeredocs));
        parser.frames.push(ParseFrame::Cmd(CmdFrame::StmtList {
            parent: root,
            stop: StmtStop::Eof,
            field: Field::None,
            req: StmtListReq::AllowEmpty,
            count: 0_u32,
        }));
        parser.run_loop()?;
        if parser.invariant_broken == Flag::Raised {
            return Err(ParseFailure::Library);
        }
        (root, parser.token_kinds)
    };

    flatten::flatten_draft(
        &storage.draft,
        root_draft,
        &mut storage.nodes,
        &storage.tokens,
        u32::from(src_len),
        token_kinds,
    )
}

impl BashParser<'_, '_> {
    /// Drive the strictly iterative continuation loop until `self.frames` is empty.
    fn run_loop(&mut self) -> Result<(), ParseFailure> {
        while let Some(frame) = self.frames.pop() {
            match frame {
                ParseFrame::Cmd(cmd) => parser_cmd::step_cmd(self, cmd)?,
                ParseFrame::Compound(comp) => parser_compound::step_compound(self, comp)?,
                ParseFrame::Word(word) => parser_word::step_word(self, word)?,
                ParseFrame::Arith(arith) => parser_arith::step_arith(self, arith)?,
                ParseFrame::Test(test) => parser_cond::step_test(self, test)?,
            }
        }
        Ok(())
    }

    /// Current byte offset as `u32`.
    #[inline]
    pub(super) fn pos_u32(&self) -> u32 {
        schemas::to_offset(self.pos).0
    }

    /// Build a `ParseFailure::Syntax` at the current byte position.
    #[inline]
    pub(super) fn syntax_err_here(&self) -> ParseFailure {
        let start = self.pos_u32();
        let end = if self.pos < self.bytes.len() {
            let mut next = self.pos.saturating_add(1_usize);
            while next < self.bytes.len() && !self.source.is_char_boundary(next) {
                next = next.saturating_add(1_usize);
            }
            schemas::to_offset(next).0
        } else {
            start
        };
        ParseFailure::Syntax(ByteSpan {
            start: Offset::from(start),
            end: Offset::from(end),
        })
    }

    /// Build a `ParseFailure::Syntax` covering `start..end`.
    #[inline]
    pub(super) const fn syntax_err_span(start: u32, end: u32) -> ParseFailure {
        ParseFailure::Syntax(ByteSpan {
            start: Offset(start),
            end: Offset(end),
        })
    }

    /// Peek byte at `self.pos`.
    #[inline]
    pub(super) fn peek(&self) -> u8 {
        self.bytes.get(self.pos).copied().unwrap_or(0_u8)
    }

    /// Peek byte at `self.pos + offset`.
    #[inline]
    pub(super) fn peek_at(&self, offset: usize) -> u8 {
        self.bytes
            .get(self.pos.saturating_add(offset))
            .copied()
            .unwrap_or(0_u8)
    }

    /// Test whether remaining input starts with `needle`.
    #[inline]
    pub(super) fn starts_with(&self, needle: &[u8]) -> Flag {
        if self
            .bytes
            .get(self.pos..)
            .is_some_and(|rest| rest.starts_with(needle))
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Test whether cursor has reached end of the active byte slice.
    #[inline]
    pub(super) fn at_eof(&self) -> Flag {
        if self.pos >= self.bytes.len() {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Whether the active here-document queue has at least one pending entry.
    #[inline]
    pub(super) fn has_pending_heredocs(&self) -> Flag {
        if self.heredocs.len() > self.heredoc_floor {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Checked UTF-8 source slice lookup, tripping `invariant_broken` on invalid bounds.
    #[inline]
    pub(super) fn source_slice(&mut self, start: usize, end: usize) -> Result<&str, ParseFailure> {
        if let Some(slice) = self.source.get(start..end) {
            Ok(slice)
        } else {
            self.invariant_broken = Flag::Raised;
            Err(ParseFailure::Library)
        }
    }

    /// Checked byte slice lookup inside `self.bytes`, tripping `invariant_broken` on invalid bounds.
    #[inline]
    pub(super) fn byte_slice(&mut self, start: usize, end: usize) -> Result<&[u8], ParseFailure> {
        if let Some(slice) = self.bytes.get(start..end) {
            Ok(slice)
        } else {
            self.invariant_broken = Flag::Raised;
            Err(ParseFailure::Library)
        }
    }

    /// Pop a completed draft node index from `self.values`, failing loudly on empty stack.
    #[inline]
    pub(super) fn pop_value(&mut self) -> Result<u32, ParseFailure> {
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
        start: u32,
        end: u32,
    ) -> Result<u32, ParseFailure> {
        let Ok(idx) = u32::try_from(self.draft.len()) else {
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
        Ok(idx)
    }

    /// Append `child` as the last child of `parent` with incoming `field`.
    #[inline]
    pub(super) fn append_child(
        &mut self,
        parent: u32,
        child: u32,
        field: Field,
    ) -> Result<(), ParseFailure> {
        let Some(cnode) = self.draft.get_mut(schemas::u32_to_usize(child)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        cnode.field = field;
        cnode.next_sibling = NONE_NODE;
        let Some(pnode) = self.draft.get(schemas::u32_to_usize(parent)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        let prev_last = pnode.last_child;
        if prev_last == NONE_NODE {
            let Some(pnode_mut) = self.draft.get_mut(schemas::u32_to_usize(parent)) else {
                self.invariant_broken = Flag::Raised;
                return Err(ParseFailure::Library);
            };
            pnode_mut.first_child = child;
            pnode_mut.last_child = child;
        } else {
            let Some(prev) = self.draft.get_mut(schemas::u32_to_usize(prev_last)) else {
                self.invariant_broken = Flag::Raised;
                return Err(ParseFailure::Library);
            };
            prev.next_sibling = child;
            let Some(pnode_mut) = self.draft.get_mut(schemas::u32_to_usize(parent)) else {
                self.invariant_broken = Flag::Raised;
                return Err(ParseFailure::Library);
            };
            pnode_mut.last_child = child;
        }
        Ok(())
    }

    /// Read a checked copy of draft node `idx`.
    #[inline]
    pub(super) fn draft_node(&mut self, idx: u32) -> Result<DraftNode, ParseFailure> {
        if let Some(&node) = self.draft.get(schemas::u32_to_usize(idx)) {
            Ok(node)
        } else {
            self.invariant_broken = Flag::Raised;
            Err(ParseFailure::Library)
        }
    }

    /// Read start byte offset of draft node `idx`.
    #[inline]
    pub(super) fn node_start(&mut self, idx: u32) -> Result<u32, ParseFailure> {
        self.draft_node(idx).map(|node| node.start)
    }

    /// Read exclusive end byte offset of draft node `idx`.
    #[inline]
    pub(super) fn node_end(&mut self, idx: u32) -> Result<u32, ParseFailure> {
        self.draft_node(idx).map(|node| node.end)
    }

    /// Update the exclusive end byte offset of draft node `idx`.
    #[inline]
    pub(super) fn set_end(&mut self, idx: u32, end: u32) -> Result<(), ParseFailure> {
        let Some(node) = self.draft.get_mut(schemas::u32_to_usize(idx)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        node.end = node.end.max(end);
        Ok(())
    }

    /// Update the `kind` of draft node `idx`.
    #[inline]
    pub(super) fn set_kind(&mut self, idx: u32, kind: Node) -> Result<(), ParseFailure> {
        let Some(node) = self.draft.get_mut(schemas::u32_to_usize(idx)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        node.kind = kind;
        Ok(())
    }

    /// Set the direct operator descriptor on draft node `idx`.
    #[inline]
    pub(super) fn set_op(&mut self, idx: u32, op: OpToken) -> Result<(), ParseFailure> {
        let Some(node) = self.draft.get_mut(schemas::u32_to_usize(idx)) else {
            self.invariant_broken = Flag::Raised;
            return Err(ParseFailure::Library);
        };
        node.op = op;
        Ok(())
    }

    /// Emit a direct significant lexical token into `self.tokens` and update `self.token_kinds`.
    #[inline]
    pub(super) fn emit_tok(&mut self, kind: Token, field: Field, start: u32, end: u32) {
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
    pub(super) fn scan_comment(&mut self) {
        let start = self.pos_u32();
        while self.pos < self.bytes.len() && self.peek() != b'\n' && self.peek() != b'\r' {
            self.pos = self.pos.saturating_add(1_usize);
        }
        let end = self.pos_u32();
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

    /// Skip horizontal spaces/tabs and backslash-newline line continuations (not `\n` or `#`).
    pub(super) fn skip_hspace(&mut self) {
        loop {
            match self.peek() {
                b' ' | b'\t' | b'\r' | b'\x0c' | b'\x0b' => {
                    self.pos = self.pos.saturating_add(1_usize);
                }
                b'\\' if self.peek_at(1_usize) == b'\n' => {
                    self.pos = self.pos.saturating_add(2_usize);
                }
                b'\\' if self.peek_at(1_usize) == b'\r' && self.peek_at(2_usize) == b'\n' => {
                    self.pos = self.pos.saturating_add(3_usize);
                }
                _ => break,
            }
        }
    }

    /// Skip horizontal spaces, comments, and newlines, pausing after `\n` if heredocs are pending.
    ///
    /// Returns `Flag::Raised` when a newline was consumed while `has_pending_heredocs() == Raised`,
    /// signaling the caller to schedule `CmdFrame::FlushHeredocs` before continuing.
    pub(super) fn skip_ws_and_newlines_or_pause(&mut self) -> Flag {
        loop {
            self.skip_hspace();
            match self.peek() {
                b'#' => self.scan_comment(),
                b'\n' => {
                    self.pos = self.pos.saturating_add(1_usize);
                    if self.has_pending_heredocs() == Flag::Raised {
                        return Flag::Raised;
                    }
                }
                _ => return Flag::Lowered,
            }
        }
    }

    /// Skip horizontal whitespace and trailing comment on the current line without consuming `\n`.
    pub(super) fn skip_hspace_and_comment(&mut self) {
        self.skip_hspace();
        if self.peek() == b'#' {
            self.scan_comment();
        }
    }

    /// Test whether `kw` appears at `self.pos` as a complete reserved word.
    pub(super) fn peek_keyword(&self, kw: &[u8]) -> Flag {
        if self.starts_with(kw) == Flag::Lowered {
            return Flag::Lowered;
        }
        let next = self.peek_at(kw.len());
        if next == 0_u8 || is_kw_boundary(next) == Flag::Raised {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Consume `kw` and emit `tok` if `peek_keyword(kw)` is raised.
    pub(super) fn eat_keyword(&mut self, kw: &[u8], tok: Token) -> Flag {
        if self.peek_keyword(kw) == Flag::Lowered {
            return Flag::Lowered;
        }
        let start = self.pos_u32();
        self.pos = self.pos.saturating_add(kw.len());
        let end = self.pos_u32();
        self.emit_tok(tok, Field::None, start, end);
        Flag::Raised
    }
}

/// Whether `byte` can terminate a Bash reserved keyword.
#[inline]
pub(super) const fn is_kw_boundary(byte: u8) -> Flag {
    if matches!(
        byte,
        b' ' | b'\t' | b'\n' | b'\r' | b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>' | b'`' | b'#'
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `byte` is valid as the first character of a Bash identifier (`[A-Za-z_]`).
#[inline]
pub(super) const fn is_ident_start(byte: u8) -> Flag {
    if byte.is_ascii_alphabetic() || byte == b'_' {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `byte` is valid as a continuation character of a Bash identifier (`[A-Za-z0-9_]`).
#[inline]
pub(super) const fn is_ident_cont(byte: u8) -> Flag {
    if byte.is_ascii_alphanumeric() || byte == b'_' {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `byte` is a Bash special variable name (`?`, `@`, `*`, `#`, `-`, `$`, `!`, `0`..`9`).
#[inline]
pub(super) const fn is_special_var(byte: u8) -> Flag {
    if matches!(
        byte,
        b'?' | b'@' | b'*' | b'#' | b'-' | b'$' | b'!' | b'0'..=b'9'
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether `text` matches a Bash numeric literal (`-?(0x|0X)?[0-9]+(#[0-9A-Za-z@_]+)?`).
pub(super) fn is_bash_number(text: &str) -> Flag {
    let bytes = text.as_bytes();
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
        .strip_prefix(b"0x")
        .or_else(|| rest.strip_prefix(b"0X"))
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
