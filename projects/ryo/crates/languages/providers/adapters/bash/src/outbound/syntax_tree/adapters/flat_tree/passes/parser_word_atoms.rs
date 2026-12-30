//! Leaf word, string literal, brace range, and extglob scanners for the Bash parser.

use super::super::constants::TOK_DOT_DOT;
use super::super::schemas;
use super::super::types::{ByteLen, NodeIdx, ParseFailure, SourcePos};
use super::parser_core::{self, BashParser};
use super::parser_frames::WordContext;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::tokens::types::Token;
use ryo_language::Flag;

/// Result of attempting to scan `{digits..digits}`.
pub(super) enum BraceMatch {
    /// Not a numeric brace range.
    None,
    /// Scanned `Node::BraceExpression`.
    Matched(NodeIdx),
}

impl BashParser<'_, '_> {
    /// Scan single-quoted `'...'` into `Node::RawString`.
    pub(super) fn scan_raw_string(&mut self) -> Result<NodeIdx, ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        while self.pos.0 < self.bytes.0.len() && self.peek().0 != b'\'' {
            self.pos.0 = self.pos.0.saturating_add(1_usize);
        }
        if self.peek().0 != b'\'' {
            return Err(self.syntax_err_here());
        }
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let end = self.pos_byte();
        self.alloc_node(Node::RawString, start, end)
    }

    /// Scan ANSI-C `$'...'` into `Node::AnsiCString`.
    pub(super) fn scan_ansi_c_string(&mut self) -> Result<NodeIdx, ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(2_usize);
        while self.pos.0 < self.bytes.0.len() && self.peek().0 != b'\'' {
            if self.peek().0 == b'\\' && self.pos.0.saturating_add(1_usize) < self.bytes.0.len() {
                self.pos.0 = self.pos.0.saturating_add(2_usize);
            } else {
                self.pos.0 = self.pos.0.saturating_add(1_usize);
            }
        }
        if self.peek().0 != b'\'' {
            return Err(self.syntax_err_here());
        }
        self.pos.0 = self.pos.0.saturating_add(1_usize);
        let end = self.pos_byte();
        self.alloc_node(Node::AnsiCString, start, end)
    }

    /// Try to scan `{digits..digits}` into `Node::BraceExpression`.
    pub(super) fn try_scan_brace_range(&mut self) -> Result<BraceMatch, ParseFailure> {
        let mut scan = self.pos.0.saturating_add(1_usize);
        let n1_s = scan;
        while self.byte_at(SourcePos(scan)).0.is_ascii_digit() {
            scan = scan.saturating_add(1_usize);
        }
        let n1_e = scan;
        if n1_e == n1_s
            || self.bytes.0.get(scan..scan.saturating_add(2_usize)) != Some(TOK_DOT_DOT.0)
        {
            return Ok(BraceMatch::None);
        }
        let dd_s = scan;
        scan = scan.saturating_add(2_usize);
        let dd_e = scan;
        let n2_s = scan;
        while self.byte_at(SourcePos(scan)).0.is_ascii_digit() {
            scan = scan.saturating_add(1_usize);
        }
        let n2_e = scan;
        if n2_e == n2_s || self.bytes.0.get(scan) != Some(&b'}') {
            return Ok(BraceMatch::None);
        }
        let lb_s = self.pos_byte();
        let lb_e = schemas::to_byte_pos(self.pos.0.saturating_add(1_usize));
        let rb_s = schemas::to_byte_pos(scan);
        let rb_e = schemas::to_byte_pos(scan.saturating_add(1_usize));
        self.pos.0 = scan.saturating_add(1_usize);
        self.emit_tok(Token::LBrace, Field::None, lb_s, lb_e);
        self.emit_tok(
            Token::DotDot,
            Field::None,
            schemas::to_byte_pos(dd_s),
            schemas::to_byte_pos(dd_e),
        );
        self.emit_tok(Token::RBrace, Field::None, rb_s, rb_e);
        let bnode = self.alloc_node(Node::BraceExpression, lb_s, rb_e)?;
        let n1 = self.alloc_node(
            Node::Number,
            schemas::to_byte_pos(n1_s),
            schemas::to_byte_pos(n1_e),
        )?;
        let n2 = self.alloc_node(
            Node::Number,
            schemas::to_byte_pos(n2_s),
            schemas::to_byte_pos(n2_e),
        )?;
        self.append_child(bnode, n1, Field::None)?;
        self.append_child(bnode, n2, Field::None)?;
        Ok(BraceMatch::Matched(bnode))
    }

    /// Scan an extglob pattern (`@(...)`, `!(...)`, `?(...)`, `+(...)`, `*(...)`) iteratively.
    pub(super) fn scan_extglob(&mut self) -> Result<NodeIdx, ParseFailure> {
        let start = self.pos_byte();
        self.pos.0 = self.pos.0.saturating_add(2_usize);
        let mut depth = 1_usize;
        while self.pos.0 < self.bytes.0.len() && depth > 0_usize {
            match self.peek().0 {
                b'\\' => self.pos.0 = self.pos.0.saturating_add(2_usize).min(self.bytes.0.len()),
                b'(' => {
                    depth = depth.saturating_add(1_usize);
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                }
                b')' => {
                    depth = depth.saturating_sub(1_usize);
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                }
                _ => self.pos.0 = self.pos.0.saturating_add(1_usize),
            }
        }
        if depth != 0_usize {
            return Err(self.syntax_err_here());
        }
        let end = self.pos_byte();
        self.alloc_node(Node::ExtglobPattern, start, end)
    }

    /// Scan an unquoted plain word chunk into `Node::Number` or `Node::Word`.
    pub(super) fn scan_plain_word_chunk(
        &mut self,
        context: WordContext,
    ) -> Result<NodeIdx, ParseFailure> {
        let start = self.pos_byte();
        while self.pos.0 < self.bytes.0.len() {
            let byte = self.peek().0;
            if matches!(byte, b'\'' | b'"' | b'$' | b'`') {
                break;
            }
            if self.at_word_end(context) == Flag::Raised {
                break;
            }
            if context != WordContext::SubscriptKey
                && matches!(byte, b'@' | b'!' | b'?' | b'+' | b'*')
                && self.peek_at(ByteLen(1_usize)).0 == b'('
            {
                break;
            }
            if byte == b'\\' {
                if self.pos.0.saturating_add(1_usize) < self.bytes.0.len() {
                    self.pos.0 = self.pos.0.saturating_add(2_usize);
                } else {
                    self.pos.0 = self.pos.0.saturating_add(1_usize);
                }
                continue;
            }
            self.pos.0 = self.pos.0.saturating_add(1_usize);
        }
        let end = self.pos_byte();
        if end == start {
            return Err(self.syntax_err_here());
        }
        let slice = self.source_slice(
            SourcePos(schemas::u32_to_usize(start.0)),
            SourcePos(schemas::u32_to_usize(end.0)),
        )?;
        let kind = if parser_core::is_bash_number(slice) == Flag::Raised {
            Node::Number
        } else {
            Node::Word
        };
        self.alloc_node(kind, start, end)
    }
}
