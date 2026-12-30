//! Pure-Rust Static + `[RYOQL EXPLAIN]` Pack Hygiene Auditor (`e2e-shootout pack-hygiene`).
//!
//! Replaces `check_pack_hygiene.py`: audits all 18 canonical benchmark linter packs
//! (or a custom `--pack-dir`) for:
//!   1. Unkeyed sibling joins (`after`/`before` sibling clauses without a keyed join predicate).
//!   2. Up-Then-Fan-Out patterns (leaf-anchored clauses ascending via `parent`/`nearest`/`ancestor`
//!      into a nested multi-valued child/descendant scan).
//!   3. Unscreened leaf-anchored rules (leaf-anchored rules with zero file-level literal screens).

use crate::gate::locate_repo_root;
use crate::torture_suite::{ChildOutcome, run_child_with_timeout};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt::Write;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

const DEFAULT_TIMEOUT_SECS: u64 = 30;
const MAX_QUERY_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_SCRATCH_BYTES: usize = 64 * 1024;
const MAX_SCRATCH_ITEMS: usize = 4096;

struct CanonicalPack {
    lang_dir: &'static str,
    linter_dir: &'static str,
    mode: &'static str,
    smoke_ext: &'static str,
    smoke_content: &'static str,
}

#[cfg(test)]
pub(crate) fn canonical_modes() -> impl Iterator<Item = &'static str> {
    CANONICAL_PACKS.iter().map(|pack| pack.mode)
}

const CANONICAL_PACKS: [CanonicalPack; 18] = [
    CanonicalPack {
        lang_dir: "bash",
        linter_dir: "shellcheck",
        mode: "bash",
        smoke_ext: "sh",
        smoke_content: "echo ok\n",
    },
    CanonicalPack {
        lang_dir: "css",
        linter_dir: "stylelint",
        mode: "css",
        smoke_ext: "css",
        smoke_content: "a { color: red; }\n",
    },
    CanonicalPack {
        lang_dir: "elixir",
        linter_dir: "credo",
        mode: "elixir",
        smoke_ext: "ex",
        smoke_content: "defmodule M do end\n",
    },
    CanonicalPack {
        lang_dir: "go",
        linter_dir: "revive",
        mode: "go",
        smoke_ext: "go",
        smoke_content: "package p\n",
    },
    CanonicalPack {
        lang_dir: "haskell",
        linter_dir: "hlint",
        mode: "haskell",
        smoke_ext: "hs",
        smoke_content: "module M where\n",
    },
    CanonicalPack {
        lang_dir: "html",
        linter_dir: "html-validate",
        mode: "html",
        smoke_ext: "html",
        smoke_content: "<!DOCTYPE html><html><body></body></html>\n",
    },
    CanonicalPack {
        lang_dir: "json",
        linter_dir: "eslint-json",
        mode: "json",
        smoke_ext: "json",
        smoke_content: "{}\n",
    },
    CanonicalPack {
        lang_dir: "json",
        linter_dir: "vacuum",
        mode: "json-vacuum",
        smoke_ext: "json",
        smoke_content: "{}\n",
    },
    CanonicalPack {
        lang_dir: "markdown",
        linter_dir: "markdownlint",
        mode: "markdown",
        smoke_ext: "md",
        smoke_content: "# Title\n",
    },
    CanonicalPack {
        lang_dir: "markdown",
        linter_dir: "vale",
        mode: "vale",
        smoke_ext: "md",
        smoke_content: "# Title\n",
    },
    CanonicalPack {
        lang_dir: "python",
        linter_dir: "ruff",
        mode: "python",
        smoke_ext: "py",
        smoke_content: "x = 1\n",
    },
    CanonicalPack {
        lang_dir: "rust",
        linter_dir: "clippy",
        mode: "rust",
        smoke_ext: "rs",
        smoke_content: "fn f() {}\n",
    },
    CanonicalPack {
        lang_dir: "rust",
        linter_dir: "tastemaker",
        mode: "tastemaker",
        smoke_ext: "rs",
        smoke_content: "fn f() {}\n",
    },
    CanonicalPack {
        lang_dir: "sql",
        linter_dir: "sqlfluff",
        mode: "sql",
        smoke_ext: "sql",
        smoke_content: "SELECT 1;\n",
    },
    CanonicalPack {
        lang_dir: "toml",
        linter_dir: "taplo",
        mode: "toml",
        smoke_ext: "toml",
        smoke_content: "a = 1\n",
    },
    CanonicalPack {
        lang_dir: "typescript",
        linter_dir: "oxlint",
        mode: "typescript",
        smoke_ext: "ts",
        smoke_content: "export const x = 1;\n",
    },
    CanonicalPack {
        lang_dir: "yaml",
        linter_dir: "vacuum",
        mode: "yaml-vacuum",
        smoke_ext: "yaml",
        smoke_content: "a: 1\n",
    },
    CanonicalPack {
        lang_dir: "yaml",
        linter_dir: "yamllint",
        mode: "yaml",
        smoke_ext: "yaml",
        smoke_content: "a: 1\n",
    },
];

/// Pinned per-pack hygiene ratchet ceilings
/// `(pack_id, max_up_then_fanout, max_static_unkeyed_sib, max_compiled_unkeyed_sib)`.
///
/// Each canonical pack is independently pinned to its exact audited static and compiled baselines
/// so zero new `Up-Then-Fan-Out` or `Unkeyed-Sib` rules can slip in while legacy `.ryoql` packs
/// await the post-0.5.0 query-builder migration.
const PACK_HYGIENE_CEILINGS: [(&str, usize, usize, usize); 18] = [
    ("bash/shellcheck", 0, 16, 19),
    ("css/stylelint", 5, 9, 10),
    ("elixir/credo", 0, 3, 15),
    ("go/revive", 0, 4, 6),
    ("haskell/hlint", 0, 1, 1),
    ("html/html-validate", 0, 2, 2),
    ("json/eslint-json", 0, 0, 1),
    ("json/vacuum", 9, 1, 1),
    ("markdown/markdownlint", 2, 1, 5),
    ("markdown/vale", 0, 1, 2),
    ("python/ruff", 33, 112, 147),
    ("rust/clippy", 1, 6, 9),
    ("rust/tastemaker", 2, 0, 2),
    ("sql/sqlfluff", 0, 1, 4),
    ("toml/taplo", 0, 0, 0),
    ("typescript/oxlint", 2, 11, 22),
    ("yaml/vacuum", 26, 0, 0),
    ("yaml/yamllint", 0, 1, 1),
];

fn is_leaf_anchor(kind: &str) -> bool {
    matches!(
        kind,
        "name"
            | "identifier"
            | "tuple"
            | "member"
            | "block-mapping-pair"
            | "flow-pair"
            | "constant"
            | "literal"
            | "string"
            | "number"
            | "plain-scalar"
            | "property-identifier"
            | "field-identifier"
            | "type-identifier"
            | "shorthand-property-identifier"
            | "key"
            | "pair"
            | "word"
            | "inline-text"
            | "token"
    )
}

fn is_fanout_field(word: &str) -> bool {
    matches!(
        word,
        "keys"
            | "values"
            | "body"
            | "elts"
            | "items"
            | "members"
            | "pairs"
            | "properties"
            | "statements"
            | "declarations"
            | "elements"
            | "targets"
            | "names"
            | "args"
            | "children"
            | "handlers"
            | "attributes"
            | "parameters"
            | "arguments"
            | "expressions"
            | "clauses"
            | "cases"
            | "entries"
            | "fields"
            | "decorators"
            | "imports"
            | "exports"
            | "specifiers"
            | "variants"
    )
}

fn is_screen_prop(prop: &str) -> bool {
    matches!(
        prop,
        "text" | "static_name" | "qualified_name" | "string_decoded" | "matches" | "file"
    )
}

#[inline]
pub(crate) fn write_into(buf: &mut String, args: std::fmt::Arguments<'_>) {
    if buf.write_fmt(args).is_err() {
        unreachable!("writing to String is infallible");
    }
}

#[inline]
pub(crate) fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

#[inline]
pub(crate) fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[inline]
pub(crate) fn is_kind_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn find_first_brace(masked: &[u8]) -> Option<usize> {
    for (idx, &b) in masked.iter().enumerate() {
        if b == b'{' {
            return Some(idx);
        }
    }
    None
}

fn find_matching_brace(masked: &[u8], open_idx: usize) -> Option<usize> {
    let mut depth: usize = 0;
    for (offset, &b) in masked[open_idx..].iter().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(open_idx + offset);
                }
            }
            _ => {}
        }
    }
    None
}

fn trim_byte_span(text: &str, start: usize, end: usize) -> (usize, usize) {
    let slice = &text[start..end];
    let lead = slice.len() - slice.trim_start().len();
    let trimmed = slice[lead..].trim_end();
    (start + lead, start + lead + trimmed.len())
}

fn parse_pattern_def_span(text: &str, start: usize, end: usize) -> Option<(&str, usize, usize)> {
    let stmt = &text[start..end];
    let rest = stmt.strip_prefix("pattern")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest_offset = stmt.len() - rest.len();
    let trimmed_rest = rest.trim_start();
    let ident_offset = rest_offset + (rest.len() - trimmed_rest.len());
    let bytes = trimmed_rest.as_bytes();
    if bytes.is_empty() || !is_ident_start(bytes[0]) {
        return None;
    }
    let after_ident =
        trimmed_rest.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let name_len = trimmed_rest.len() - after_ident.len();
    let name = &trimmed_rest[..name_len];
    let after_ws = after_ident.trim_start();
    let after_eq = after_ws.strip_prefix('=')?;
    let rhs_trimmed_lead = after_eq.trim_start();
    let rhs = rhs_trimmed_lead.trim_end();
    let rhs_start = start
        + ident_offset
        + name_len
        + (after_ident.len() - after_ws.len())
        + 1
        + (after_eq.len() - rhs_trimmed_lead.len());
    Some((name, rhs_start, rhs_start + rhs.len()))
}

fn starts_with_keyword(s: &str, kw: &str) -> bool {
    let Some(rest) = s.strip_prefix(kw) else {
        return false;
    };
    rest.as_bytes().first().is_none_or(|&b| !is_ident_cont(b))
}

fn cut_alt_head<'a>(alt: &'a str, alt_masked: &[u8]) -> &'a str {
    let mut cut = alt.len();
    for (i, &b) in alt_masked.iter().enumerate() {
        if b == b'{' {
            cut = i;
            break;
        }
        if b == b'w'
            && alt_masked[i..].starts_with(b"where")
            && (i == 0 || !is_ident_cont(alt_masked[i - 1]))
            && alt_masked.get(i + 5).is_none_or(|&n| !is_ident_cont(n))
        {
            cut = i;
            break;
        }
    }
    alt[..cut].trim()
}

fn strip_leading_binding(head: &str) -> &str {
    let bytes = head.as_bytes();
    if bytes.is_empty() || !is_ident_start(bytes[0]) {
        return head;
    }
    let after_ident = head.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_');
    if let Some(after_colon) = after_ident.trim_start().strip_prefix(':') {
        after_colon.trim_start()
    } else {
        head
    }
}

enum ParsedHead<'a> {
    None,
    PatternRef(&'a str),
    Kind(&'a str),
}

fn parse_alt_head<'a>(alt: &'a str, alt_masked: &[u8]) -> ParsedHead<'a> {
    let mut head = cut_alt_head(alt, alt_masked);
    if head.is_empty() {
        return ParsedHead::None;
    }
    head = strip_leading_binding(head);
    if let Some(pat_name) = head.strip_prefix('@') {
        return ParsedHead::PatternRef(pat_name.trim());
    }
    if head.starts_with("token ") {
        return ParsedHead::Kind("token");
    }
    if let Some(rest) = head.strip_prefix("element ") {
        head = rest.trim_start();
    }
    if head.starts_with("except ") {
        return ParsedHead::None;
    }
    if let Some(rest) = head.strip_prefix('"') {
        let after_q = rest.trim_start_matches(|c: char| c != '"');
        let end_q = rest.len() - after_q.len();
        if after_q.starts_with('"') && end_q > 0 {
            return ParsedHead::Kind(&rest[..end_q]);
        }
        return ParsedHead::None;
    }
    let bytes = head.as_bytes();
    if !bytes.is_empty() && is_ident_start(bytes[0]) {
        let tail =
            head.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        let end = head.len() - tail.len();
        return ParsedHead::Kind(&head[..end]);
    }
    ParsedHead::None
}

#[derive(Copy, Clone)]
enum WorkItem {
    Expr(usize, usize),
    Alt(usize, usize),
}

struct HeadKindAcc<'a> {
    visited: BTreeSet<&'a str>,
    kinds: BTreeSet<&'a str>,
    leaf_kinds: BTreeSet<&'a str>,
}

impl<'a> HeadKindAcc<'a> {
    fn new() -> Self {
        Self {
            visited: BTreeSet::new(),
            kinds: BTreeSet::new(),
            leaf_kinds: BTreeSet::new(),
        }
    }

    fn reset(&mut self) {
        self.visited = BTreeSet::new();
        self.kinds = BTreeSet::new();
        self.leaf_kinds = BTreeSet::new();
    }

    fn record_kind(&mut self, kind: &'a str) {
        self.kinds.insert(kind);
        if is_leaf_anchor(kind) {
            self.leaf_kinds.insert(kind);
        }
    }
}

struct HeadKindResolver {
    worklist: Vec<WorkItem>,
}

impl HeadKindResolver {
    fn new() -> Self {
        Self {
            worklist: Vec::with_capacity(64),
        }
    }

    fn enqueue_alts(&mut self, masked: &[u8], expr_start: usize, expr_end: usize) {
        let mut depth: usize = 0;
        let mut paren: usize = 0;
        let mut alt_start = expr_start;
        for (offset, &b) in masked[expr_start..expr_end].iter().enumerate() {
            match b {
                b'{' => depth += 1,
                b'}' => depth = depth.saturating_sub(1),
                b'(' => paren += 1,
                b')' => paren = paren.saturating_sub(1),
                b'|' if depth == 0 && paren == 0 => {
                    self.worklist
                        .push(WorkItem::Alt(alt_start, expr_start + offset));
                    alt_start = expr_start + offset + 1;
                }
                _ => {}
            }
        }
        self.worklist.push(WorkItem::Alt(alt_start, expr_end));
    }

    pub(crate) fn extract<'a>(
        &mut self,
        text: &'a str,
        masked: &[u8],
        expr_span: (usize, usize),
        raw_defs: &BTreeMap<&'a str, (usize, usize)>,
        acc: &mut HeadKindAcc<'a>,
    ) {
        self.worklist.clear();
        self.worklist.shrink_to(MAX_SCRATCH_ITEMS);
        self.worklist.push(WorkItem::Expr(expr_span.0, expr_span.1));
        while let Some(item) = self.worklist.pop() {
            match item {
                WorkItem::Expr(start, end) => self.enqueue_alts(masked, start, end),
                WorkItem::Alt(start, end) => {
                    match parse_alt_head(&text[start..end], &masked[start..end]) {
                        ParsedHead::None => {}
                        ParsedHead::Kind(kind) => acc.record_kind(kind),
                        ParsedHead::PatternRef(pat_name) => {
                            if let Some(&(rhs_s, rhs_e)) = raw_defs.get(pat_name)
                                && acc.visited.insert(pat_name)
                            {
                                self.worklist.push(WorkItem::Expr(rhs_s, rhs_e));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Search `s` for a multi-valued child/descendant fan-out indicator (`has`, `contains`, or
/// `<fanout_field>:`) not preceded by `[A-Za-z0-9_-]`.
fn find_fanout_scan_token(s: &str) -> Option<&str> {
    enum State {
        Idle,
        InWord(usize),
        AfterFanoutField(usize),
    }

    let bytes = s.as_bytes();
    let mut state = State::Idle;
    for (i, &b) in bytes.iter().enumerate() {
        match state {
            State::Idle => {
                if is_ident_start(b) && (i == 0 || !is_kind_cont(bytes[i - 1])) {
                    state = State::InWord(i);
                }
            }
            State::InWord(start) => {
                if !is_ident_cont(b) {
                    let word = &s[start..i];
                    if word == "has" || word == "contains" {
                        return Some(word);
                    }
                    if is_fanout_field(word) {
                        if b == b':' {
                            return Some(&s[start..=i]);
                        }
                        if b.is_ascii_whitespace() {
                            state = State::AfterFanoutField(start);
                        } else {
                            state = State::Idle;
                        }
                    } else {
                        state = State::Idle;
                    }
                }
            }
            State::AfterFanoutField(start) => {
                if b == b':' {
                    return Some(&s[start..=i]);
                }
                if !b.is_ascii_whitespace() {
                    if is_ident_start(b) && !is_kind_cont(bytes[i - 1]) {
                        state = State::InWord(i);
                    } else {
                        state = State::Idle;
                    }
                }
            }
        }
    }
    if let State::InWord(start) = state {
        let word = &s[start..];
        if word == "has" || word == "contains" {
            return Some(word);
        }
    }
    None
}

fn find_up_clause_open_brace(body_masked: &[u8], start_after_kw: usize) -> Option<usize> {
    let mut paren: usize = 0;
    for (offset, &b) in body_masked[start_after_kw..].iter().enumerate() {
        let pos = start_after_kw + offset;
        if b == b'(' {
            paren += 1;
        } else if b == b')' {
            paren = paren.saturating_sub(1);
        } else if paren == 0 {
            if b == b'{' {
                return Some(pos);
            }
            if matches!(b, b',' | b';' | b'}') || body_masked[pos..].starts_with(b"where") {
                return None;
            }
        }
    }
    None
}

/// Detect `<ident>.<ident> = <ident>.<ident>` in `tail_masked` in a single O(N) pass.
fn has_where_field_equality(tail_masked: &[u8]) -> bool {
    enum State {
        Idle,
        Ident1,
        AfterDot1,
        Ident2,
        BeforeEq,
        AfterEq,
        Ident3,
        AfterDot2,
    }

    let mut state = State::Idle;
    for (i, &b) in tail_masked.iter().enumerate() {
        state = match state {
            State::Idle => {
                if is_ident_start(b) && (i == 0 || !is_ident_cont(tail_masked[i - 1])) {
                    State::Ident1
                } else {
                    State::Idle
                }
            }
            State::Ident1 => {
                if is_ident_cont(b) {
                    State::Ident1
                } else if b == b'.' {
                    State::AfterDot1
                } else {
                    State::Idle
                }
            }
            State::AfterDot1 => {
                if is_ident_start(b) {
                    State::Ident2
                } else {
                    State::Idle
                }
            }
            State::Ident2 => {
                if is_ident_cont(b) {
                    State::Ident2
                } else if b == b'.' {
                    State::AfterDot1
                } else if b.is_ascii_whitespace() {
                    State::BeforeEq
                } else if b == b'=' {
                    State::AfterEq
                } else {
                    State::Idle
                }
            }
            State::BeforeEq => {
                if b.is_ascii_whitespace() {
                    State::BeforeEq
                } else if b == b'=' {
                    State::AfterEq
                } else if is_ident_start(b) {
                    State::Ident1
                } else {
                    State::Idle
                }
            }
            State::AfterEq => {
                if b.is_ascii_whitespace() {
                    State::AfterEq
                } else if is_ident_start(b) {
                    State::Ident3
                } else {
                    State::Idle
                }
            }
            State::Ident3 => {
                if is_ident_cont(b) {
                    State::Ident3
                } else if b == b'.' {
                    State::AfterDot2
                } else {
                    State::Idle
                }
            }
            State::AfterDot2 => {
                if is_ident_start(b) {
                    return true;
                }
                State::Idle
            }
        };
    }
    false
}

/// Check if `before` ends with `last `, `first `, or `count(`.
fn preceded_by_bounded_sibling_prefix(before: &[u8]) -> bool {
    let trimmed = before.trim_ascii_end();
    if let Some(before_paren) = trimmed.strip_suffix(b"(") {
        let kw = before_paren.trim_ascii_end();
        if let Some(prefix) = kw.strip_suffix(b"count")
            && prefix.last().is_none_or(|&b| !is_kind_cont(b))
        {
            return true;
        }
        return false;
    }
    if trimmed.len() == before.len() {
        return false;
    }
    if let Some(prefix) = trimmed.strip_suffix(b"last")
        && prefix.last().is_none_or(|&b| !is_kind_cont(b))
    {
        return true;
    }
    if let Some(prefix) = trimmed.strip_suffix(b"first")
        && prefix.last().is_none_or(|&b| !is_kind_cont(b))
    {
        return true;
    }
    false
}

/// Single-pass check for standalone `by <ident>` inside a sibling clause segment before
/// the next top-level `,` or unmatched `}`.
fn sibling_segment_has_by_prop(rest: &[u8]) -> bool {
    enum ByState {
        Idle,
        B,
        By,
        AfterByWs,
    }

    let mut depth: usize = 0;
    let mut state = ByState::Idle;
    for (i, &b) in rest.iter().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            b',' if depth == 0 => break,
            _ => {}
        }
        state = match state {
            ByState::Idle => {
                if b == b'b' && (i == 0 || !is_ident_cont(rest[i - 1])) {
                    ByState::B
                } else {
                    ByState::Idle
                }
            }
            ByState::B => {
                if b == b'y' {
                    ByState::By
                } else {
                    ByState::Idle
                }
            }
            ByState::By => {
                if b.is_ascii_whitespace() {
                    ByState::AfterByWs
                } else {
                    ByState::Idle
                }
            }
            ByState::AfterByWs => {
                if b.is_ascii_whitespace() {
                    ByState::AfterByWs
                } else if is_ident_start(b) {
                    return true;
                } else {
                    ByState::Idle
                }
            }
        };
    }
    false
}

pub(crate) fn has_static_unkeyed_sibling_join_masked(stmt_masked: &[u8]) -> bool {
    let Some(first_brace) = find_first_brace(stmt_masked) else {
        return false;
    };
    let Some(close_brace) = find_matching_brace(stmt_masked, first_brace) else {
        return false;
    };
    let tail_masked = &stmt_masked[close_brace + 1..];
    if has_where_field_equality(tail_masked) {
        return false;
    }
    let body_masked = &stmt_masked[first_brace + 1..close_brace];
    let mut word_start: Option<usize> = None;
    for (i, &b) in body_masked.iter().enumerate() {
        match word_start {
            None => {
                if is_ident_start(b) && (i == 0 || !is_kind_cont(body_masked[i - 1])) {
                    word_start = Some(i);
                }
            }
            Some(start) => {
                if !is_ident_cont(b) {
                    let word = &body_masked[start..i];
                    if (word == b"after" || word == b"before")
                        && !preceded_by_bounded_sibling_prefix(&body_masked[..start])
                        && !sibling_segment_has_by_prop(&body_masked[i..])
                    {
                        return true;
                    }
                    word_start = None;
                }
            }
        }
    }
    if let Some(start) = word_start {
        let word = &body_masked[start..];
        if (word == b"after" || word == b"before")
            && !preceded_by_bounded_sibling_prefix(&body_masked[..start])
        {
            return true;
        }
    }
    false
}

fn rest_has_screen_op(rest: &str) -> bool {
    let trimmed = rest.trim_start();
    if trimmed.starts_with('=')
        || trimmed.starts_with("starts_with")
        || trimmed.starts_with("ends_with")
        || trimmed.starts_with("matches")
    {
        return true;
    }
    if let Some(after_in) = trimmed.strip_prefix("in")
        && after_in.starts_with(char::is_whitespace)
        && after_in.trim_start().starts_with('[')
    {
        return true;
    }
    false
}

pub(crate) fn has_static_literal_screen(match_stmt: &str) -> bool {
    enum State {
        Idle,
        AfterDot,
        InProp(usize),
    }

    let bytes = match_stmt.as_bytes();
    let mut state = State::Idle;
    for (i, &b) in bytes.iter().enumerate() {
        match state {
            State::Idle => {
                if b == b'.' {
                    state = State::AfterDot;
                }
            }
            State::AfterDot => {
                if is_ident_start(b) {
                    state = State::InProp(i);
                } else if b != b'.' {
                    state = State::Idle;
                }
            }
            State::InProp(start) => {
                if !is_ident_cont(b) {
                    let prop = &match_stmt[start..i];
                    if is_screen_prop(prop) && rest_has_screen_op(&match_stmt[i..]) {
                        return true;
                    }
                    state = if b == b'.' {
                        State::AfterDot
                    } else {
                        State::Idle
                    };
                }
            }
        }
    }
    false
}

#[derive(Copy, Clone)]
struct UpThenFanoutEntry {
    rule_start: usize,
    rule_end: usize,
    detail_start: usize,
    detail_end: usize,
}

#[derive(Default)]
struct UpThenFanoutStore {
    rule_arena: String,
    detail_arena: String,
    entries: Vec<UpThenFanoutEntry>,
    distinct_rules: usize,
    last_rule_start: usize,
    last_rule_end: usize,
}

impl UpThenFanoutStore {
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn distinct_rule_count(&self) -> usize {
        self.distinct_rules
    }

    fn entry_rule(&self, entry: UpThenFanoutEntry) -> &str {
        &self.rule_arena[entry.rule_start..entry.rule_end]
    }

    fn entry_detail(&self, entry: UpThenFanoutEntry) -> &str {
        &self.detail_arena[entry.detail_start..entry.detail_end]
    }

    fn append_rule_span(&mut self, rule_name: &str) -> (usize, usize) {
        let same_as_last = !self.entries.is_empty()
            && &self.rule_arena[self.last_rule_start..self.last_rule_end] == rule_name;
        if same_as_last {
            return (self.last_rule_start, self.last_rule_end);
        }
        let rule_start = self.rule_arena.len();
        self.rule_arena.push_str(rule_name);
        let rule_end = self.rule_arena.len();
        self.distinct_rules += 1;
        self.last_rule_start = rule_start;
        self.last_rule_end = rule_end;
        (rule_start, rule_end)
    }

    fn record_formatted(
        &mut self,
        rule_name: &str,
        leaf_kinds: &BTreeSet<&str>,
        raw_header: &str,
        scan_tok: &str,
    ) {
        let (rule_start, rule_end) = self.append_rule_span(rule_name);
        let detail_start = self.detail_arena.len();
        self.detail_arena.push_str("leaf(");
        for (idx, kind) in leaf_kinds.iter().enumerate() {
            if idx > 0 {
                self.detail_arena.push(',');
            }
            self.detail_arena.push_str(kind);
        }
        self.detail_arena.push_str(") -> ");
        for (idx, tok) in raw_header.split_whitespace().enumerate() {
            if idx > 0 {
                self.detail_arena.push(' ');
            }
            self.detail_arena.push_str(tok);
        }
        self.detail_arena.push_str(" { ... ");
        self.detail_arena.push_str(scan_tok);
        self.detail_arena.push_str(" ... }");
        let detail_end = self.detail_arena.len();
        self.entries.push(UpThenFanoutEntry {
            rule_start,
            rule_end,
            detail_start,
            detail_end,
        });
    }

    #[cfg(test)]
    fn record_raw(&mut self, rule_name: &str, detail: &str) {
        let (rule_start, rule_end) = self.append_rule_span(rule_name);
        let detail_start = self.detail_arena.len();
        self.detail_arena.push_str(detail);
        let detail_end = self.detail_arena.len();
        self.entries.push(UpThenFanoutEntry {
            rule_start,
            rule_end,
            detail_start,
            detail_end,
        });
    }

    pub(crate) fn scan_match_stmt(
        &mut self,
        rule_name: &str,
        match_stmt: &str,
        stmt_masked: &[u8],
        leaf_kinds: &BTreeSet<&str>,
    ) {
        if leaf_kinds.is_empty() {
            return;
        }
        let Some(first_brace) = find_first_brace(stmt_masked) else {
            return;
        };
        let Some(close_brace) = find_matching_brace(stmt_masked, first_brace) else {
            return;
        };
        let body = &match_stmt[first_brace + 1..close_brace];
        let body_masked = &stmt_masked[first_brace + 1..close_brace];
        let mut word_start: Option<usize> = None;
        for (i, &b) in body_masked.iter().enumerate() {
            match word_start {
                None => {
                    if is_ident_start(b) && (i == 0 || !is_kind_cont(body_masked[i - 1])) {
                        word_start = Some(i);
                    }
                }
                Some(start) => {
                    if !is_ident_cont(b) {
                        let word = &body_masked[start..i];
                        if matches!(word, b"parent" | b"nearest" | b"ancestor")
                            && let Some(bo) = find_up_clause_open_brace(body_masked, i)
                            && let Some(bc) = find_matching_brace(body_masked, bo)
                            && let Ok(inner_masked) = std::str::from_utf8(&body_masked[bo + 1..bc])
                            && let Some(scan_tok) = find_fanout_scan_token(inner_masked)
                        {
                            self.record_formatted(
                                rule_name,
                                leaf_kinds,
                                &body[start..bo],
                                scan_tok,
                            );
                        }
                        word_start = None;
                    }
                }
            }
        }
    }
}

struct QueryBuffer {
    file_buf: String,
    masked: Vec<u8>,
    stmt_spans: Vec<(usize, usize)>,
}

impl QueryBuffer {
    fn new() -> Self {
        Self {
            file_buf: String::with_capacity(8192),
            masked: Vec::with_capacity(8192),
            stmt_spans: Vec::with_capacity(64),
        }
    }

    #[cfg(test)]
    pub(crate) fn load_text(&mut self, text: &str) {
        self.file_buf.clear();
        self.file_buf.shrink_to(MAX_SCRATCH_BYTES);
        self.file_buf.push_str(text);
        self.mask_and_split();
    }

    pub(crate) fn load_file(&mut self, path: &Path, err_buf: &mut String) -> Result<(), String> {
        let meta = match fs::metadata(path) {
            Ok(m) => m,
            Err(err) => {
                err_buf.clear();
                write_into(
                    err_buf,
                    format_args!("failed to read {}: {err}", path.display()),
                );
                return Err(std::mem::take(err_buf));
            }
        };
        if meta.len() > MAX_QUERY_FILE_BYTES {
            err_buf.clear();
            write_into(
                err_buf,
                format_args!(
                    "query file {} exceeds max size ({} > {MAX_QUERY_FILE_BYTES} bytes)",
                    path.display(),
                    meta.len()
                ),
            );
            return Err(std::mem::take(err_buf));
        }
        let file = match fs::File::open(path) {
            Ok(f) => f,
            Err(err) => {
                err_buf.clear();
                write_into(
                    err_buf,
                    format_args!("failed to read {}: {err}", path.display()),
                );
                return Err(std::mem::take(err_buf));
            }
        };
        self.file_buf.clear();
        self.file_buf.shrink_to(MAX_SCRATCH_BYTES);
        let mut limited = file.take(MAX_QUERY_FILE_BYTES);
        if let Err(err) = limited.read_to_string(&mut self.file_buf) {
            err_buf.clear();
            write_into(
                err_buf,
                format_args!("failed to read {}: {err}", path.display()),
            );
            return Err(std::mem::take(err_buf));
        }
        self.mask_and_split();
        Ok(())
    }

    /// Replace quoted string interiors with ASCII spaces while keeping exact byte length
    /// and preserving newlines and quote delimiters, then split top-level `;` statements.
    pub(crate) fn mask_and_split(&mut self) {
        self.masked.clear();
        self.masked.shrink_to(MAX_SCRATCH_BYTES);
        self.stmt_spans.clear();
        self.stmt_spans.shrink_to(MAX_SCRATCH_ITEMS);

        let mut in_str = false;
        let mut escaped = false;
        let mut depth: usize = 0;
        let mut paren: usize = 0;
        let mut start = 0;

        for (i, &b) in self.file_buf.as_bytes().iter().enumerate() {
            let out_b = if in_str {
                if escaped {
                    escaped = false;
                    if b == b'\n' { b'\n' } else { b' ' }
                } else if b == b'\\' {
                    escaped = true;
                    b' '
                } else if b == b'"' {
                    in_str = false;
                    b'"'
                } else if b == b'\n' {
                    b'\n'
                } else {
                    b' '
                }
            } else if b == b'"' {
                in_str = true;
                b'"'
            } else {
                b
            };
            self.masked.push(out_b);
            match out_b {
                b'{' => depth += 1,
                b'}' => depth = depth.saturating_sub(1),
                b'(' => paren += 1,
                b')' => paren = paren.saturating_sub(1),
                b';' if depth == 0 && paren == 0 => {
                    let (ts, te) = trim_byte_span(&self.file_buf, start, i);
                    if ts < te {
                        self.stmt_spans.push((ts, te));
                    }
                    start = i + 1;
                }
                _ => {}
            }
        }
        let (ts, te) = trim_byte_span(&self.file_buf, start, self.file_buf.len());
        if ts < te {
            self.stmt_spans.push((ts, te));
        }
    }
}

#[derive(Default)]
struct ExplainMetrics {
    rules: usize,
    clauses: usize,
    screened: usize,
    unscreened: usize,
    compiled_rules: Vec<String>,
    unscreened_rules: Vec<String>,
    unkeyed_sib_rules: Vec<String>,
    error: Option<String>,
}

#[derive(Default)]
struct ExplainSummary {
    found: bool,
    rules: Option<usize>,
    clauses: Option<usize>,
    screened: Option<usize>,
    unscreened: Option<usize>,
    unkeyed_sibs: Option<usize>,
}

struct ExplainProbe {
    probe_args: [String; 12],
    smoke_name: String,
    list_content: String,
    err_buf: String,
}

impl ExplainProbe {
    fn new() -> Self {
        Self {
            probe_args: [
                String::from("--mode"),
                String::with_capacity(32),
                String::from("--pack-dir"),
                String::with_capacity(256),
                String::from("--repo-root"),
                String::with_capacity(256),
                String::from("--files-list"),
                String::with_capacity(256),
                String::from("--workers"),
                String::from("1"),
                String::from("--profile-ryoql"),
                String::from("--include-ruf100"),
            ],
            smoke_name: String::with_capacity(32),
            list_content: String::with_capacity(64),
            err_buf: String::with_capacity(256),
        }
    }

    pub(crate) fn populate_args(
        &mut self,
        mode: &str,
        pack_dir: &Path,
        repo_root: &Path,
        list_file: &Path,
    ) -> &[String] {
        self.probe_args[1].clear();
        self.probe_args[1].shrink_to(MAX_SCRATCH_BYTES);
        self.probe_args[1].push_str(mode);

        self.probe_args[3].clear();
        self.probe_args[3].shrink_to(MAX_SCRATCH_BYTES);
        write_into(
            &mut self.probe_args[3],
            format_args!("{}", pack_dir.display()),
        );

        self.probe_args[5].clear();
        self.probe_args[5].shrink_to(MAX_SCRATCH_BYTES);
        write_into(
            &mut self.probe_args[5],
            format_args!("{}", repo_root.display()),
        );

        self.probe_args[7].clear();
        self.probe_args[7].shrink_to(MAX_SCRATCH_BYTES);
        write_into(
            &mut self.probe_args[7],
            format_args!("{}", list_file.display()),
        );

        let argc = if mode == "python" { 12 } else { 11 };
        &self.probe_args[..argc]
    }

    fn parse_summary_tokens(&mut self, rest: &str, summary: &mut ExplainSummary) -> bool {
        for tok in rest.split_whitespace() {
            let Some((k, v)) = tok.split_once('=') else {
                self.err_buf.clear();
                self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                write_into(
                    &mut self.err_buf,
                    format_args!("malformed [RYOQL EXPLAIN] summary token {tok:?} (missing '=')"),
                );
                return false;
            };
            let Ok(num) = v.parse::<usize>() else {
                self.err_buf.clear();
                self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                write_into(
                    &mut self.err_buf,
                    format_args!(
                        "malformed [RYOQL EXPLAIN] summary token {k}={v} (invalid integer)"
                    ),
                );
                return false;
            };
            match k {
                "rules" => summary.rules = Some(num),
                "clauses" => summary.clauses = Some(num),
                "screened" => summary.screened = Some(num),
                "unscreened" => summary.unscreened = Some(num),
                "unkeyed_sibs" => summary.unkeyed_sibs = Some(num),
                _ => {}
            }
        }
        true
    }

    pub(crate) fn parse_stderr(&mut self, stderr: &str) -> ExplainMetrics {
        let mut metrics = ExplainMetrics::default();
        let mut summary = ExplainSummary::default();
        let mut saw_compiled_list = false;
        let mut saw_unscreened_list = false;
        let mut saw_unkeyed_sib_list = false;

        for line in stderr.lines() {
            let Some((_, after_tag)) = line.split_once("[RYOQL EXPLAIN]") else {
                continue;
            };
            let rest = after_tag.trim();
            if rest.starts_with("rules=") {
                summary.found = true;
                if !self.parse_summary_tokens(rest, &mut summary) {
                    metrics.error = Some(std::mem::take(&mut self.err_buf));
                    return metrics;
                }
                continue;
            }
            if let Some((head, raw_list)) = rest.split_once("):")
                && let Some((key, raw_count)) = head.split_once('(')
            {
                let trimmed_list = raw_list.trim();
                let key = key.trim();
                if matches!(
                    key,
                    "compiled_rules" | "unscreened_rules" | "unkeyed_sib_rules"
                ) {
                    let Ok(declared_count) = raw_count.trim().parse::<usize>() else {
                        self.err_buf.clear();
                        self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                        write_into(
                            &mut self.err_buf,
                            format_args!(
                                "malformed [RYOQL EXPLAIN] {key} declared count ({raw_count:?})"
                            ),
                        );
                        metrics.error = Some(std::mem::take(&mut self.err_buf));
                        return metrics;
                    };
                    match serde_json::from_str::<Vec<String>>(trimmed_list) {
                        Ok(parsed) => {
                            if parsed.len() != declared_count {
                                self.err_buf.clear();
                                self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                                write_into(
                                    &mut self.err_buf,
                                    format_args!(
                                        "[RYOQL EXPLAIN] {key} count mismatch: declared {declared_count}, parsed {}",
                                        parsed.len()
                                    ),
                                );
                                metrics.error = Some(std::mem::take(&mut self.err_buf));
                                return metrics;
                            }
                            match key {
                                "compiled_rules" => {
                                    saw_compiled_list = true;
                                    metrics.compiled_rules = parsed;
                                }
                                "unscreened_rules" => {
                                    saw_unscreened_list = true;
                                    metrics.unscreened_rules = parsed;
                                }
                                "unkeyed_sib_rules" => {
                                    saw_unkeyed_sib_list = true;
                                    metrics.unkeyed_sib_rules = parsed;
                                }
                                _ => {}
                            }
                        }
                        Err(err) => {
                            self.err_buf.clear();
                            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                            write_into(
                                &mut self.err_buf,
                                format_args!(
                                    "malformed [RYOQL EXPLAIN] {key} list ({trimmed_list}): {err}"
                                ),
                            );
                            metrics.error = Some(std::mem::take(&mut self.err_buf));
                            return metrics;
                        }
                    }
                }
            }
        }

        if !summary.found {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            self.err_buf.push_str("missing [RYOQL EXPLAIN] output");
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return metrics;
        }
        let (Some(r), Some(c), Some(s), Some(u)) = (
            summary.rules,
            summary.clauses,
            summary.screened,
            summary.unscreened,
        ) else {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            self.err_buf.push_str(
                "incomplete [RYOQL EXPLAIN] summary (requires rules, clauses, screened, unscreened)",
            );
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return metrics;
        };
        if r == 0 {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            self.err_buf.push_str("[RYOQL EXPLAIN] reported rules=0");
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return metrics;
        }
        if c == 0 {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(
                &mut self.err_buf,
                format_args!("[RYOQL EXPLAIN] reported rules={r} with clauses=0"),
            );
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return metrics;
        }
        if c < r {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(
                &mut self.err_buf,
                format_args!(
                    "[RYOQL EXPLAIN] reported clauses={c} < rules={r} (every compiled rule must have >= 1 clause)"
                ),
            );
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return metrics;
        }
        if s.saturating_add(u) != c {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(
                &mut self.err_buf,
                format_args!(
                    "[RYOQL EXPLAIN] clause sum mismatch: screened({s}) + unscreened({u}) != clauses({c})"
                ),
            );
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return metrics;
        }
        if !saw_compiled_list || !saw_unscreened_list || !saw_unkeyed_sib_list {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            self.err_buf.push_str(
                "missing required [RYOQL EXPLAIN] compiled_rules/unscreened_rules/unkeyed_sib_rules list",
            );
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return metrics;
        }
        if metrics.compiled_rules.len() != r {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(
                &mut self.err_buf,
                format_args!(
                    "[RYOQL EXPLAIN] compiled_rules len {} != rules={r}",
                    metrics.compiled_rules.len()
                ),
            );
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return metrics;
        }
        if (u > 0) != !metrics.unscreened_rules.is_empty() {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(
                &mut self.err_buf,
                format_args!(
                    "[RYOQL EXPLAIN] unscreened={u} conflicts with unscreened_rules len {}",
                    metrics.unscreened_rules.len()
                ),
            );
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return metrics;
        }
        if let Some(usib) = summary.unkeyed_sibs
            && (usib > 0) != !metrics.unkeyed_sib_rules.is_empty()
        {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(
                &mut self.err_buf,
                format_args!(
                    "[RYOQL EXPLAIN] unkeyed_sibs={usib} conflicts with unkeyed_sib_rules len {}",
                    metrics.unkeyed_sib_rules.len()
                ),
            );
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return metrics;
        }
        metrics.rules = r;
        metrics.clauses = c;
        metrics.screened = s;
        metrics.unscreened = u;
        metrics
    }

    pub(crate) fn reconcile_inventory(
        &mut self,
        metrics: &mut ExplainMetrics,
        discovered_rules: &[String],
    ) {
        if metrics.error.is_some() {
            return;
        }
        if metrics.rules != discovered_rules.len() {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(
                &mut self.err_buf,
                format_args!(
                    "[RYOQL EXPLAIN] rule inventory mismatch: probed rules={} != discovered .ryoql files={}",
                    metrics.rules,
                    discovered_rules.len()
                ),
            );
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return;
        }
        let mut expected: BTreeSet<&str> = BTreeSet::new();
        for name in discovered_rules {
            expected.insert(name.as_str());
        }
        let mut actual: BTreeSet<&str> = BTreeSet::new();
        for name in &metrics.compiled_rules {
            actual.insert(name.as_str());
        }
        if actual.len() != metrics.compiled_rules.len() {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(
                &mut self.err_buf,
                format_args!(
                    "[RYOQL EXPLAIN] duplicate rule names in compiled_rules ({} unique of {})",
                    actual.len(),
                    metrics.compiled_rules.len()
                ),
            );
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return;
        }
        if actual != expected {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            self.err_buf
                .push_str("[RYOQL EXPLAIN] compiled_rules name mismatch: missing=[");
            for (idx, name) in expected.difference(&actual).take(8).enumerate() {
                if idx > 0 {
                    self.err_buf.push_str(", ");
                }
                write_into(&mut self.err_buf, format_args!("{name:?}"));
            }
            self.err_buf.push_str("] extra=[");
            for (idx, name) in actual.difference(&expected).take(8).enumerate() {
                if idx > 0 {
                    self.err_buf.push_str(", ");
                }
                write_into(&mut self.err_buf, format_args!("{name:?}"));
            }
            self.err_buf.push(']');
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return;
        }
        let mut unknown_count = 0_usize;
        for name in &metrics.unscreened_rules {
            if !expected.contains(name.as_str()) {
                if unknown_count == 0 {
                    self.err_buf.clear();
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    self.err_buf
                        .push_str("[RYOQL EXPLAIN] unscreened_rules contains unknown rule(s): [");
                } else {
                    self.err_buf.push_str(", ");
                }
                write_into(&mut self.err_buf, format_args!("{name:?}"));
                unknown_count += 1;
                if unknown_count == 8 {
                    break;
                }
            }
        }
        if unknown_count > 0 {
            self.err_buf.push(']');
            metrics.error = Some(std::mem::take(&mut self.err_buf));
            return;
        }
        let mut unkeyed_unknown = 0_usize;
        for name in &metrics.unkeyed_sib_rules {
            if !expected.contains(name.as_str()) {
                if unkeyed_unknown == 0 {
                    self.err_buf.clear();
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    self.err_buf
                        .push_str("[RYOQL EXPLAIN] unkeyed_sib_rules contains unknown rule(s): [");
                } else {
                    self.err_buf.push_str(", ");
                }
                write_into(&mut self.err_buf, format_args!("{name:?}"));
                unkeyed_unknown += 1;
                if unkeyed_unknown == 8 {
                    break;
                }
            }
        }
        if unkeyed_unknown > 0 {
            self.err_buf.push(']');
            metrics.error = Some(std::mem::take(&mut self.err_buf));
        }
    }

    pub(crate) fn run(
        &mut self,
        binary: &Path,
        mode: &str,
        pack_dir: &Path,
        smoke_ext: &str,
        smoke_content: &str,
        timeout: Duration,
    ) -> ExplainMetrics {
        let Ok(td) = tempfile::tempdir() else {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            self.err_buf.push_str("failed to create tempdir");
            return ExplainMetrics {
                error: Some(std::mem::take(&mut self.err_buf)),
                ..ExplainMetrics::default()
            };
        };
        self.smoke_name.clear();
        self.smoke_name.shrink_to(MAX_SCRATCH_BYTES);
        write_into(&mut self.smoke_name, format_args!("empty.{smoke_ext}"));
        if let Err(err) = fs::write(td.path().join(&self.smoke_name), smoke_content) {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(&mut self.err_buf, format_args!("write smoke file: {err}"));
            return ExplainMetrics {
                error: Some(std::mem::take(&mut self.err_buf)),
                ..ExplainMetrics::default()
            };
        }
        let list_file = td.path().join("files.list");
        self.list_content.clear();
        self.list_content.shrink_to(MAX_SCRATCH_BYTES);
        self.list_content.push_str(&self.smoke_name);
        self.list_content.push('\n');
        if let Err(err) = fs::write(&list_file, &self.list_content) {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(&mut self.err_buf, format_args!("write files.list: {err}"));
            return ExplainMetrics {
                error: Some(std::mem::take(&mut self.err_buf)),
                ..ExplainMetrics::default()
            };
        }
        let args = self.populate_args(mode, pack_dir, td.path(), &list_file);
        match run_child_with_timeout(binary, args, timeout) {
            Err(err) => ExplainMetrics {
                error: Some(err),
                ..ExplainMetrics::default()
            },
            Ok(ChildOutcome::TimedOut) => {
                self.err_buf.clear();
                self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                write_into(
                    &mut self.err_buf,
                    format_args!("timeout >{}s", timeout.as_secs()),
                );
                ExplainMetrics {
                    error: Some(std::mem::take(&mut self.err_buf)),
                    ..ExplainMetrics::default()
                }
            }
            Ok(ChildOutcome::Finished { rc, stdout, stderr }) => {
                if rc != 0 {
                    let err_src = if !stderr.trim().is_empty() {
                        stderr.trim()
                    } else {
                        stdout.trim()
                    };
                    self.err_buf.clear();
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    if let Some(last) = err_src.lines().last() {
                        self.err_buf.push_str(last);
                    } else {
                        write_into(&mut self.err_buf, format_args!("rc={rc}"));
                    }
                    return ExplainMetrics {
                        error: Some(std::mem::take(&mut self.err_buf)),
                        ..ExplainMetrics::default()
                    };
                }
                self.parse_stderr(&stderr)
            }
        }
    }
}

#[derive(Default)]
struct PackReport {
    pack_id: String,
    mode: String,
    rule_count: usize,
    clause_count: usize,
    explain: Option<ExplainMetrics>,
    unscreened_leaf_rules: Vec<String>,
    up_then_fanout: UpThenFanoutStore,
    static_unkeyed_sib_rules: Vec<String>,
}

impl PackReport {
    fn unkeyed_sib_rules(&self) -> &[String] {
        if let Some(ex) = &self.explain
            && ex.error.is_none()
        {
            return &ex.unkeyed_sib_rules;
        }
        &self.static_unkeyed_sib_rules
    }
}

struct PackSpec<'a> {
    pack_id: &'a str,
    mode: &'a str,
    pack_dir: &'a Path,
    smoke_ext: &'a str,
    smoke_content: &'a str,
}

#[derive(Default)]
struct RuleOutcome {
    clauses: usize,
    has_leaf: bool,
    has_unscreened_leaf: bool,
    has_unkeyed_sib: bool,
}

struct PackAuditor {
    query: QueryBuffer,
    resolver: HeadKindResolver,
    probe: ExplainProbe,
    path_buf: PathBuf,
    err_buf: String,
    copy_buf: String,
}

impl PackAuditor {
    fn new() -> Self {
        Self {
            query: QueryBuffer::new(),
            resolver: HeadKindResolver::new(),
            probe: ExplainProbe::new(),
            path_buf: PathBuf::with_capacity(256),
            err_buf: String::with_capacity(256),
            copy_buf: String::with_capacity(64),
        }
    }

    pub(crate) fn discover_rule_names(&mut self, pack_dir: &Path) -> Result<Vec<String>, String> {
        self.path_buf.clear();
        self.path_buf.shrink_to(MAX_SCRATCH_BYTES);
        self.path_buf.push(pack_dir);
        self.path_buf.push("rules");
        if !self.path_buf.is_dir() {
            self.err_buf.clear();
            self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
            write_into(
                &mut self.err_buf,
                format_args!("pack rules directory missing: {}", self.path_buf.display()),
            );
            return Err(std::mem::take(&mut self.err_buf));
        }
        let entries = match fs::read_dir(&self.path_buf) {
            Ok(rd) => rd,
            Err(err) => {
                self.err_buf.clear();
                self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                write_into(
                    &mut self.err_buf,
                    format_args!("failed to read {}: {err}", self.path_buf.display()),
                );
                return Err(std::mem::take(&mut self.err_buf));
            }
        };
        let mut sorted_names: BTreeSet<String> = BTreeSet::new();
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(err) => {
                    self.err_buf.clear();
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    write_into(&mut self.err_buf, format_args!("{err}"));
                    return Err(std::mem::take(&mut self.err_buf));
                }
            };
            let fname = entry.file_name();
            self.path_buf.push(&fname);
            let is_dir = self.path_buf.is_dir();
            let has_query = if is_dir {
                self.path_buf.push("query.ryoql");
                let ok = self.path_buf.is_file();
                self.path_buf.pop();
                ok
            } else {
                false
            };
            self.path_buf.pop();
            if has_query {
                let name = match fname.into_string() {
                    Ok(s) => s,
                    Err(os) => os.to_string_lossy().into_owned(),
                };
                sorted_names.insert(name);
            }
        }
        Ok(sorted_names.into_iter().collect())
    }

    pub(crate) fn analyze_loaded_rule(
        &mut self,
        rule_name: &str,
        report: &mut PackReport,
    ) -> RuleOutcome {
        let text = self.query.file_buf.as_str();
        let masked = self.query.masked.as_slice();
        let mut raw_defs: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for &(s, e) in &self.query.stmt_spans {
            if let Some((name, rhs_s, rhs_e)) = parse_pattern_def_span(text, s, e) {
                raw_defs.insert(name, (rhs_s, rhs_e));
            }
        }

        let mut outcome = RuleOutcome::default();
        let mut acc = HeadKindAcc::new();
        for &(s, e) in &self.query.stmt_spans {
            let stmt = &text[s..e];
            if !starts_with_keyword(stmt, "match") {
                continue;
            }
            outcome.clauses += 1;
            let (am_s, am_e) = trim_byte_span(text, s + "match".len(), e);
            acc.reset();
            self.resolver
                .extract(text, masked, (am_s, am_e), &raw_defs, &mut acc);
            if acc.kinds.is_empty()
                && let Some(rest) = text[am_s..am_e].strip_prefix('@')
            {
                let after_pname =
                    rest.trim_start_matches(|c: char| !c.is_whitespace() && c != '{' && c != ';');
                let pname = &rest[..rest.len() - after_pname.len()];
                if let Some(&rhs_span) = raw_defs.get(pname) {
                    acc.reset();
                    acc.visited.insert(pname);
                    self.resolver
                        .extract(text, masked, rhs_span, &raw_defs, &mut acc);
                }
            }

            if !acc.leaf_kinds.is_empty() {
                outcome.has_leaf = true;
                if !has_static_literal_screen(stmt) {
                    outcome.has_unscreened_leaf = true;
                }
                report.up_then_fanout.scan_match_stmt(
                    rule_name,
                    stmt,
                    &masked[s..e],
                    &acc.leaf_kinds,
                );
            }

            if has_static_unkeyed_sibling_join_masked(&masked[s..e]) {
                outcome.has_unkeyed_sib = true;
            }
        }
        outcome
    }

    pub(crate) fn audit_pack(
        &mut self,
        spec: &PackSpec<'_>,
        binary: Option<&Path>,
        timeout: Duration,
    ) -> Result<PackReport, String> {
        let rule_names = self.discover_rule_names(spec.pack_dir)?;

        let mut report = PackReport::default();
        report.pack_id.push_str(spec.pack_id);
        report.mode.push_str(spec.mode);
        report.rule_count = rule_names.len();

        let mut leaf_anchored_idx: BTreeSet<usize> = BTreeSet::new();
        let mut static_unscreened_idx: BTreeSet<usize> = BTreeSet::new();
        let mut static_unkeyed_idx: BTreeSet<usize> = BTreeSet::new();

        self.path_buf.clear();
        self.path_buf.shrink_to(MAX_SCRATCH_BYTES);
        self.path_buf.push(spec.pack_dir);
        self.path_buf.push("rules");

        for (rule_idx, rule_name) in rule_names.iter().enumerate() {
            self.path_buf.push(rule_name);
            self.path_buf.push("query.ryoql");
            let load_res = self.query.load_file(&self.path_buf, &mut self.err_buf);
            self.path_buf.pop();
            self.path_buf.pop();
            load_res?;

            let outcome = self.analyze_loaded_rule(rule_name, &mut report);
            report.clause_count += outcome.clauses;
            if outcome.has_leaf {
                leaf_anchored_idx.insert(rule_idx);
            }
            if outcome.has_unscreened_leaf {
                static_unscreened_idx.insert(rule_idx);
            }
            if outcome.has_unkeyed_sib {
                static_unkeyed_idx.insert(rule_idx);
            }
        }

        let mut explain = binary.map(|bin| {
            self.probe.run(
                bin,
                spec.mode,
                spec.pack_dir,
                spec.smoke_ext,
                spec.smoke_content,
                timeout,
            )
        });
        if let Some(ex) = explain.as_mut() {
            self.probe.reconcile_inventory(ex, &rule_names);
        }

        let use_explain_unscreened = explain.as_ref().is_some_and(|ex| ex.error.is_none());
        let mut explain_unscreened_set: BTreeSet<&str> = BTreeSet::new();
        if let Some(ex) = &explain
            && ex.error.is_none()
        {
            for name in &ex.unscreened_rules {
                explain_unscreened_set.insert(name.as_str());
            }
        }

        for (idx, name) in rule_names.into_iter().enumerate() {
            let is_unscreened_leaf = if use_explain_unscreened {
                leaf_anchored_idx.contains(&idx) && explain_unscreened_set.contains(name.as_str())
            } else {
                static_unscreened_idx.contains(&idx)
            };
            let is_unkeyed = static_unkeyed_idx.contains(&idx);
            if is_unscreened_leaf && is_unkeyed {
                self.copy_buf.clear();
                self.copy_buf.shrink_to(MAX_SCRATCH_BYTES);
                self.copy_buf.push_str(&name);
                report
                    .static_unkeyed_sib_rules
                    .push(std::mem::take(&mut self.copy_buf));
                report.unscreened_leaf_rules.push(name);
            } else if is_unscreened_leaf {
                report.unscreened_leaf_rules.push(name);
            } else if is_unkeyed {
                report.static_unkeyed_sib_rules.push(name);
            }
        }

        report.explain = explain;
        Ok(report)
    }
}

fn mode_smoke(mode: &str) -> (&'static str, &'static str) {
    for pack in &CANONICAL_PACKS {
        if pack.mode == mode {
            return (pack.smoke_ext, pack.smoke_content);
        }
    }
    ("txt", "\n")
}

fn print_summary_table(reports: &[PackReport]) {
    println!(
        "| Pack | Mode | Rules | Clauses | Screened | Unscreened | Unscreened-Leaf | Unkeyed-Sib | Up-Then-Fan-Out | Status |"
    );
    println!("|---|---|---:|---:|---:|---:|---:|---:|---:|---|");

    let mut tot_rules = 0_usize;
    let mut tot_clauses = 0_usize;
    let mut tot_screened = 0_usize;
    let mut tot_unscreened = 0_usize;
    let mut tot_unscreened_leaf = 0_usize;
    let mut tot_unkeyed_sib = 0_usize;
    let mut tot_utf = 0_usize;
    let mut any_explain_ok = false;

    let mut screened_buf = String::with_capacity(16);
    let mut unscreened_buf = String::with_capacity(16);
    let mut status_buf = String::with_capacity(64);

    for rep in reports {
        screened_buf.clear();
        unscreened_buf.clear();
        let (rules, clauses) = match &rep.explain {
            Some(ex) if ex.error.is_none() => {
                any_explain_ok = true;
                tot_screened += ex.screened;
                tot_unscreened += ex.unscreened;
                write_into(&mut screened_buf, format_args!("{}", ex.screened));
                write_into(&mut unscreened_buf, format_args!("{}", ex.unscreened));
                (ex.rules, ex.clauses)
            }
            Some(_) => {
                screened_buf.push_str("ERR");
                unscreened_buf.push_str("ERR");
                (rep.rule_count, rep.clause_count)
            }
            None => {
                screened_buf.push('—');
                unscreened_buf.push('—');
                (rep.rule_count, rep.clause_count)
            }
        };

        let ul_cnt = rep.unscreened_leaf_rules.len();
        let us_cnt = rep.unkeyed_sib_rules().len();
        let utf_cnt = rep.up_then_fanout.distinct_rule_count();

        tot_rules += rules;
        tot_clauses += clauses;
        tot_unscreened_leaf += ul_cnt;
        tot_unkeyed_sib += us_cnt;
        tot_utf += utf_cnt;

        status_buf.clear();
        if let Some(ex) = &rep.explain
            && ex.error.is_some()
        {
            status_buf.push_str("EXPLAIN_ERR");
        }
        if utf_cnt > 0 {
            if !status_buf.is_empty() {
                status_buf.push_str(", ");
            }
            write_into(&mut status_buf, format_args!("UP_FANOUT({utf_cnt})"));
        }
        if us_cnt > 0 {
            if !status_buf.is_empty() {
                status_buf.push_str(", ");
            }
            write_into(&mut status_buf, format_args!("UNKEYED_SIB({us_cnt})"));
        }
        let status = if status_buf.is_empty() {
            "OK"
        } else {
            status_buf.as_str()
        };

        println!(
            "| {} | {} | {rules} | {clauses} | {screened_buf} | {unscreened_buf} | {ul_cnt} | {us_cnt} | {utf_cnt} | {status} |",
            rep.pack_id, rep.mode
        );
    }

    if reports.len() > 1 {
        screened_buf.clear();
        unscreened_buf.clear();
        if any_explain_ok {
            write_into(&mut screened_buf, format_args!("{tot_screened}"));
            write_into(&mut unscreened_buf, format_args!("{tot_unscreened}"));
        } else {
            screened_buf.push('—');
            unscreened_buf.push('—');
        }
        println!(
            "| **TOTAL ({} packs)** | — | **{tot_rules}** | **{tot_clauses}** | **{screened_buf}** | **{unscreened_buf}** | **{tot_unscreened_leaf}** | **{tot_unkeyed_sib}** | **{tot_utf}** | — |",
            reports.len()
        );
    }
}

struct DetailPrinter {
    sample_buf: String,
    sample_chars: usize,
    joined_buf: String,
}

impl DetailPrinter {
    fn new() -> Self {
        Self {
            sample_buf: String::with_capacity(256),
            sample_chars: 0,
            joined_buf: String::with_capacity(256),
        }
    }

    fn push_sample_capped(&mut self, text: &str) {
        for ch in text.chars() {
            if self.sample_chars >= 200 {
                break;
            }
            self.sample_buf.push(ch);
            self.sample_chars += 1;
        }
    }

    fn write_joined_csv(&mut self, items: &[String]) {
        self.joined_buf.clear();
        self.joined_buf.shrink_to(MAX_SCRATCH_BYTES);
        for (idx, item) in items.iter().enumerate() {
            if idx > 0 {
                self.joined_buf.push_str(", ");
            }
            self.joined_buf.push_str(item);
        }
    }

    pub(crate) fn print_pack(&mut self, rep: &PackReport, verbose: bool) {
        let has_explain_err = rep.explain.as_ref().is_some_and(|ex| ex.error.is_some());
        let unkeyed = rep.unkeyed_sib_rules();
        let has_findings = !rep.up_then_fanout.is_empty()
            || !unkeyed.is_empty()
            || (verbose && !rep.unscreened_leaf_rules.is_empty());
        if !has_findings && !has_explain_err {
            return;
        }
        println!("\n### {} ({})", rep.pack_id, rep.mode);
        if let Some(ex) = &rep.explain
            && let Some(err) = &ex.error
        {
            println!("- **EXPLAIN error:** {err}");
        }
        if !rep.up_then_fanout.is_empty() {
            println!(
                "- **Up-Then-Fan-Out rules ({}):**",
                rep.up_then_fanout.distinct_rule_count()
            );
            let mut prev_rule: Option<&str> = None;
            let mut seen: BTreeSet<&str> = BTreeSet::new();
            for &entry in &rep.up_then_fanout.entries {
                let rule = rep.up_then_fanout.entry_rule(entry);
                let detail = rep.up_then_fanout.entry_detail(entry);
                if prev_rule != Some(rule) {
                    if let Some(prev) = prev_rule {
                        println!("  - `{prev}`: {}", self.sample_buf);
                    }
                    prev_rule = Some(rule);
                    seen.clear();
                    self.sample_buf.clear();
                    self.sample_buf.shrink_to(MAX_SCRATCH_BYTES);
                    self.sample_chars = 0;
                }
                if seen.insert(detail) {
                    if !self.sample_buf.is_empty() {
                        self.push_sample_capped("; ");
                    }
                    self.push_sample_capped(detail);
                }
            }
            if let Some(prev) = prev_rule {
                println!("  - `{prev}`: {}", self.sample_buf);
            }
        }
        if !unkeyed.is_empty() {
            let shown_len = if verbose {
                unkeyed.len()
            } else {
                unkeyed.len().min(20)
            };
            self.write_joined_csv(&unkeyed[..shown_len]);
            if shown_len == unkeyed.len() {
                println!(
                    "- **Unkeyed sibling join rules ({}):** {}",
                    unkeyed.len(),
                    self.joined_buf
                );
            } else {
                println!(
                    "- **Unkeyed sibling join rules ({}):** {} ... (+{} more)",
                    unkeyed.len(),
                    self.joined_buf,
                    unkeyed.len() - shown_len
                );
            }
        }
        if verbose && !rep.unscreened_leaf_rules.is_empty() {
            self.write_joined_csv(&rep.unscreened_leaf_rules);
            println!(
                "- **Unscreened leaf-anchored rules ({}):** {}",
                rep.unscreened_leaf_rules.len(),
                self.joined_buf
            );
        }
    }
}

fn print_details(reports: &[PackReport], verbose: bool) {
    let mut printer = DetailPrinter::new();
    for rep in reports {
        printer.print_pack(rep, verbose);
    }
}

fn check_ratchet_ceilings(reports: &[PackReport]) -> Vec<String> {
    let ceilings: BTreeMap<&str, (usize, usize, usize)> = PACK_HYGIENE_CEILINGS
        .iter()
        .map(|&(id, max_utf, max_static_unkeyed, max_compiled_unkeyed)| {
            (id, (max_utf, max_static_unkeyed, max_compiled_unkeyed))
        })
        .collect();
    let mut violations = Vec::with_capacity(reports.len());
    let mut msg = String::with_capacity(128);
    for rep in reports {
        let Some(&(max_utf, max_static_unkeyed, max_compiled_unkeyed)) =
            ceilings.get(rep.pack_id.as_str())
        else {
            msg.clear();
            write_into(
                &mut msg,
                format_args!(
                    "{}: pack missing from PACK_HYGIENE_CEILINGS ratchet table",
                    rep.pack_id
                ),
            );
            violations.push(std::mem::take(&mut msg));
            continue;
        };
        let utf = rep.up_then_fanout.distinct_rule_count();
        if utf > max_utf {
            msg.clear();
            write_into(
                &mut msg,
                format_args!(
                    "{}: Up-Then-Fan-Out count {utf} exceeded pinned ceiling {max_utf}",
                    rep.pack_id
                ),
            );
            violations.push(std::mem::take(&mut msg));
        }
        let static_unkeyed = rep.static_unkeyed_sib_rules.len();
        if static_unkeyed > max_static_unkeyed {
            msg.clear();
            write_into(
                &mut msg,
                format_args!(
                    "{}: static Unkeyed-Sib count {static_unkeyed} exceeded pinned ceiling {max_static_unkeyed}",
                    rep.pack_id
                ),
            );
            violations.push(std::mem::take(&mut msg));
        }
        if let Some(ex) = &rep.explain {
            if let Some(err) = &ex.error {
                msg.clear();
                write_into(
                    &mut msg,
                    format_args!("{}: EXPLAIN error ({err})", rep.pack_id),
                );
                violations.push(std::mem::take(&mut msg));
            } else {
                let compiled_unkeyed = ex.unkeyed_sib_rules.len();
                if compiled_unkeyed > max_compiled_unkeyed {
                    msg.clear();
                    write_into(
                        &mut msg,
                        format_args!(
                            "{}: compiled Unkeyed-Sib count {compiled_unkeyed} exceeded pinned ceiling {max_compiled_unkeyed}",
                            rep.pack_id
                        ),
                    );
                    violations.push(std::mem::take(&mut msg));
                }
            }
        }
    }
    violations
}

fn check_strict_violations(reports: &[PackReport]) -> Vec<String> {
    let mut violations = Vec::with_capacity(reports.len());
    let mut msg = String::with_capacity(128);
    for rep in reports {
        if !rep.up_then_fanout.is_empty() {
            msg.clear();
            write_into(
                &mut msg,
                format_args!(
                    "{}: {} Up-Then-Fan-Out rule(s)",
                    rep.pack_id,
                    rep.up_then_fanout.distinct_rule_count()
                ),
            );
            violations.push(std::mem::take(&mut msg));
        }
        if !rep.unkeyed_sib_rules().is_empty() {
            msg.clear();
            write_into(
                &mut msg,
                format_args!(
                    "{}: {} unkeyed sibling rule(s)",
                    rep.pack_id,
                    rep.unkeyed_sib_rules().len()
                ),
            );
            violations.push(std::mem::take(&mut msg));
        }
        if let Some(ex) = &rep.explain
            && let Some(err) = &ex.error
        {
            msg.clear();
            write_into(
                &mut msg,
                format_args!("{}: EXPLAIN error ({err})", rep.pack_id),
            );
            violations.push(std::mem::take(&mut msg));
        }
    }
    violations
}

struct HygieneCli<'a> {
    summary: bool,
    strict: bool,
    ratchet: bool,
    verbose: bool,
    static_only: bool,
    pack_dir: Option<&'a Path>,
    mode: Option<&'a str>,
    timeout_secs: u64,
}

fn parse_hygiene_cli(args: &[String]) -> Result<HygieneCli<'_>, String> {
    let mut cli = HygieneCli {
        summary: false,
        strict: false,
        ratchet: false,
        verbose: false,
        static_only: false,
        pack_dir: None,
        mode: None,
        timeout_secs: DEFAULT_TIMEOUT_SECS,
    };
    let mut err_buf = String::with_capacity(0);
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--summary" => cli.summary = true,
            "--strict" => cli.strict = true,
            "--ratchet" => cli.ratchet = true,
            "--verbose" | "-v" => cli.verbose = true,
            "--static-only" => cli.static_only = true,
            "--pack-dir" => {
                i += 1;
                let Some(val) = args.get(i).map(String::as_str) else {
                    write_into(&mut err_buf, format_args!("missing value for {arg}"));
                    return Err(err_buf);
                };
                cli.pack_dir = Some(Path::new(val));
            }
            "--mode" => {
                i += 1;
                let Some(val) = args.get(i).map(String::as_str) else {
                    write_into(&mut err_buf, format_args!("missing value for {arg}"));
                    return Err(err_buf);
                };
                cli.mode = Some(val);
            }
            "--timeout" => {
                i += 1;
                let Some(raw) = args.get(i).map(String::as_str) else {
                    write_into(&mut err_buf, format_args!("missing value for {arg}"));
                    return Err(err_buf);
                };
                cli.timeout_secs = match raw.parse::<u64>() {
                    Ok(secs) => secs,
                    Err(err) => {
                        write_into(&mut err_buf, format_args!("invalid --timeout {raw}: {err}"));
                        return Err(err_buf);
                    }
                };
                if cli.timeout_secs == 0 {
                    err_buf.push_str("--timeout must be >= 1");
                    return Err(err_buf);
                }
            }
            "--help" | "-h" => {
                println!(
                    "Usage: e2e-shootout pack-hygiene [--summary] [--strict] [--ratchet] [--verbose|-v] [--static-only] [--pack-dir <dir>] [--mode <mode>] [--timeout <secs>]"
                );
                std::process::exit(0);
            }
            other => {
                write_into(
                    &mut err_buf,
                    format_args!("unknown pack-hygiene argument: {other}"),
                );
                return Err(err_buf);
            }
        }
        i += 1;
    }
    Ok(cli)
}

/// Entry point for `e2e-shootout pack-hygiene`.
pub(crate) fn run_pack_hygiene(args: &[String]) -> Result<(), String> {
    let cli = parse_hygiene_cli(args)?;
    let binary = if cli.static_only {
        None
    } else {
        match env::current_exe() {
            Ok(exe) => Some(exe),
            Err(err) => {
                let mut msg = String::with_capacity(64);
                write_into(
                    &mut msg,
                    format_args!("failed to locate current_exe: {err}"),
                );
                return Err(msg);
            }
        }
    };
    let timeout = Duration::from_secs(cli.timeout_secs);
    let mut auditor = PackAuditor::new();
    let mut reports = Vec::with_capacity(CANONICAL_PACKS.len());

    if let Some(pack_dir) = cli.pack_dir {
        if !pack_dir.is_dir() {
            let mut msg = String::with_capacity(96);
            write_into(
                &mut msg,
                format_args!("pack directory not found: {}", pack_dir.display()),
            );
            return Err(msg);
        }
        let mode = cli.mode.unwrap_or("python");
        let (ext, content) = mode_smoke(mode);
        let mut pack_id = String::with_capacity(128);
        write_into(&mut pack_id, format_args!("{}", pack_dir.display()));
        let spec = PackSpec {
            pack_id: &pack_id,
            mode,
            pack_dir,
            smoke_ext: ext,
            smoke_content: content,
        };
        reports.push(auditor.audit_pack(&spec, binary.as_deref(), timeout)?);
    } else {
        let repo_root = locate_repo_root()?;
        let adapters_dir = repo_root.join("projects/ryo/crates/languages/providers/adapters");
        let mut pdir_buf = PathBuf::with_capacity(256);
        let mut err_buf = String::with_capacity(0);
        let mut matched = 0_usize;
        for pack in &CANONICAL_PACKS {
            if let Some(filter) = cli.mode
                && filter != pack.mode
            {
                continue;
            }
            pdir_buf.clear();
            pdir_buf.push(&adapters_dir);
            pdir_buf.push(pack.lang_dir);
            pdir_buf.push("benchmarks/linters");
            pdir_buf.push(pack.linter_dir);
            if !pdir_buf.is_dir() {
                write_into(
                    &mut err_buf,
                    format_args!(
                        "canonical pack directory missing for {}/{}: {}",
                        pack.lang_dir,
                        pack.linter_dir,
                        pdir_buf.display()
                    ),
                );
                return Err(err_buf);
            }
            matched += 1;
        }
        if matched == 0 {
            return Err(String::from("no packs matched"));
        }

        let mut pack_id_buf = String::with_capacity(64);
        for pack in &CANONICAL_PACKS {
            if let Some(filter) = cli.mode
                && filter != pack.mode
            {
                continue;
            }
            pdir_buf.clear();
            pdir_buf.push(&adapters_dir);
            pdir_buf.push(pack.lang_dir);
            pdir_buf.push("benchmarks/linters");
            pdir_buf.push(pack.linter_dir);
            pack_id_buf.clear();
            write_into(
                &mut pack_id_buf,
                format_args!("{}/{}", pack.lang_dir, pack.linter_dir),
            );
            let spec = PackSpec {
                pack_id: &pack_id_buf,
                mode: pack.mode,
                pack_dir: &pdir_buf,
                smoke_ext: pack.smoke_ext,
                smoke_content: pack.smoke_content,
            };
            reports.push(auditor.audit_pack(&spec, binary.as_deref(), timeout)?);
        }
    }

    if cli.summary || !cli.verbose {
        print_summary_table(&reports);
    }
    if !cli.summary || cli.verbose {
        print_details(&reports, cli.verbose);
    }

    if cli.ratchet {
        let violations = check_ratchet_ceilings(&reports);
        if !violations.is_empty() {
            eprintln!("\nPACK HYGIENE RATCHET FAILED:");
            for v in &violations {
                eprintln!("  - {v}");
            }
            let mut msg = String::with_capacity(64);
            write_into(
                &mut msg,
                format_args!(
                    "pack hygiene ratchet failed ({} violation(s))",
                    violations.len()
                ),
            );
            return Err(msg);
        }
    }

    if cli.strict {
        let violations = check_strict_violations(&reports);
        if !violations.is_empty() {
            eprintln!("\nSTRICT HYGIENE CHECK FAILED:");
            for v in &violations {
                eprintln!("  - {v}");
            }
            let mut msg = String::with_capacity(64);
            write_into(
                &mut msg,
                format_args!(
                    "strict pack hygiene failed ({} violation(s))",
                    violations.len()
                ),
            );
            return Err(msg);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask_strings_test(src: &str) -> String {
        let mut qbuf = QueryBuffer::new();
        qbuf.load_text(src);
        String::from_utf8(qbuf.masked).expect("masked utf8")
    }

    fn has_static_unkeyed_sibling_join_test(stmt: &str) -> bool {
        let mut qbuf = QueryBuffer::new();
        qbuf.load_text(stmt);
        has_static_unkeyed_sibling_join_masked(&qbuf.masked)
    }

    #[test]
    fn mask_strings_preserves_byte_length_with_utf8() {
        let src = r#"match name { text = "café \"quote\" \n", parent dict { keys: tuple } };"#;
        let masked = mask_strings_test(src);
        assert_eq!(masked.len(), src.len());
        assert!(!masked.contains("quote"));
        assert!(masked.contains("parent dict"));
    }

    #[test]
    fn detects_up_then_fanout_on_leaf_anchor() {
        let stmt = r#"match t: tuple { parent dict { keys: constant } }"#;
        let mut qbuf = QueryBuffer::new();
        qbuf.load_text(stmt);
        let defs = BTreeMap::new();
        let mut resolver = HeadKindResolver::new();
        let mut acc = HeadKindAcc::new();
        resolver.extract(
            &qbuf.file_buf,
            &qbuf.masked,
            ("match ".len(), qbuf.file_buf.len()),
            &defs,
            &mut acc,
        );
        assert!(acc.kinds.contains("tuple"));
        let mut store = UpThenFanoutStore::default();
        store.scan_match_stmt("R001", &qbuf.file_buf, &qbuf.masked, &acc.leaf_kinds);
        assert_eq!(store.entries.len(), 1);
        assert!(store.entry_detail(store.entries[0]).contains("keys:"));
    }

    #[test]
    fn unkeyed_sibling_distinguishes_keyed_and_bounded() {
        assert!(has_static_unkeyed_sibling_join_test(
            "match stmt { after import-stmt }"
        ));
        assert!(!has_static_unkeyed_sibling_join_test(
            "match member { after member by static_name }"
        ));
        assert!(!has_static_unkeyed_sibling_join_test(
            "match stmt { last after stmt }"
        ));
        assert!(!has_static_unkeyed_sibling_join_test(
            "match a: member { after b: member } where a.static_name = b.static_name"
        ));
    }

    #[test]
    fn parses_ryoql_explain_stderr_output() {
        let stderr = concat!(
            "[RYOQL EXPLAIN] rules=3 clauses=5 screened=3 unscreened=2 token_roots=1 keyed_sibs=2 unkeyed_sibs=1 descendants=1 ancestors=1 cfg=0 max_anchor_fanout=3\n",
            "[RYOQL EXPLAIN] compiled_rules(3): [\"R001\", \"R002\", \"R003\"]\n",
            "[RYOQL EXPLAIN] unscreened_rules(2): [\"R001\", \"R002\"]\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(1): [\"R003\"]\n"
        );
        let mut probe = ExplainProbe::new();
        let m = probe.parse_stderr(stderr);
        assert!(m.error.is_none(), "{:?}", m.error);
        assert_eq!(m.rules, 3);
        assert_eq!(m.clauses, 5);
        assert_eq!(m.screened, 3);
        assert_eq!(m.unscreened, 2);
        assert_eq!(m.compiled_rules, vec!["R001", "R002", "R003"]);
        assert_eq!(m.unscreened_rules, vec!["R001", "R002"]);
        assert_eq!(m.unkeyed_sib_rules, vec!["R003"]);
    }

    #[test]
    fn rejects_malformed_explain_rule_lists() {
        let stderr = concat!(
            "[RYOQL EXPLAIN] rules=2 clauses=4 screened=3 unscreened=1\n",
            "[RYOQL EXPLAIN] compiled_rules(2): [\"R001\", \"R002\"]\n",
            "[RYOQL EXPLAIN] unscreened_rules(1): [\"R001\"]\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(1): [not valid json\n"
        );
        let mut probe = ExplainProbe::new();
        let m = probe.parse_stderr(stderr);
        assert!(
            m.error
                .as_deref()
                .is_some_and(|e| e.contains("malformed [RYOQL EXPLAIN] unkeyed_sib_rules list")),
            "expected malformed list error, got {:?}",
            m.error
        );
    }

    #[test]
    fn rejects_malformed_summary_tokens_missing_keys_and_count_mismatches() {
        let mut probe = ExplainProbe::new();
        let bad_rules = concat!(
            "[RYOQL EXPLAIN] rules=bad clauses=88 screened=70 unscreened=18\n",
            "[RYOQL EXPLAIN] compiled_rules(1): [\"R001\"]\n",
            "[RYOQL EXPLAIN] unscreened_rules(1): [\"R001\"]\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(0): []\n"
        );
        assert!(
            probe
                .parse_stderr(bad_rules)
                .error
                .as_deref()
                .is_some_and(|e| e.contains("rules=bad")),
            "rules=bad must fail explicitly"
        );

        let bad_clauses = concat!(
            "[RYOQL EXPLAIN] rules=10 clauses=bad screened=10 unscreened=0\n",
            "[RYOQL EXPLAIN] compiled_rules(1): [\"R001\"]\n",
            "[RYOQL EXPLAIN] unscreened_rules(0): []\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(0): []\n"
        );
        assert!(
            probe
                .parse_stderr(bad_clauses)
                .error
                .as_deref()
                .is_some_and(|e| e.contains("clauses=bad")),
            "clauses=bad must fail explicitly"
        );

        let missing_key = concat!(
            "[RYOQL EXPLAIN] rules=1 clauses=1 screened=1\n",
            "[RYOQL EXPLAIN] compiled_rules(1): [\"R001\"]\n",
            "[RYOQL EXPLAIN] unscreened_rules(0): []\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(0): []\n"
        );
        assert!(
            probe
                .parse_stderr(missing_key)
                .error
                .as_deref()
                .is_some_and(|e| e.contains("incomplete [RYOQL EXPLAIN] summary")),
            "missing required summary key must fail"
        );

        let count_mismatch = concat!(
            "[RYOQL EXPLAIN] rules=2 clauses=4 screened=2 unscreened=2\n",
            "[RYOQL EXPLAIN] compiled_rules(2): [\"R001\", \"R002\"]\n",
            "[RYOQL EXPLAIN] unscreened_rules(2): [\"R001\"]\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(0): []\n"
        );
        assert!(
            probe
                .parse_stderr(count_mismatch)
                .error
                .as_deref()
                .is_some_and(|e| e.contains("count mismatch")),
            "declared list count mismatch must fail"
        );

        let missing_list = "[RYOQL EXPLAIN] rules=1 clauses=1 screened=1 unscreened=0\n";
        assert!(
            probe
                .parse_stderr(missing_list)
                .error
                .as_deref()
                .is_some_and(|e| e.contains("missing required [RYOQL EXPLAIN]")),
            "missing required rule lists must fail"
        );

        let zero_clauses = concat!(
            "[RYOQL EXPLAIN] rules=10 clauses=0 screened=0 unscreened=0\n",
            "[RYOQL EXPLAIN] compiled_rules(0): []\n",
            "[RYOQL EXPLAIN] unscreened_rules(0): []\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(0): []\n"
        );
        assert!(
            probe
                .parse_stderr(zero_clauses)
                .error
                .as_deref()
                .is_some_and(|e| e.contains("clauses=0")),
            "rules > 0 with clauses == 0 must fail closed"
        );

        // Codex R4.05 counterexample: rules=418, clauses=1, screened=1, unscreened=0.
        let clauses_lt_rules = concat!(
            "[RYOQL EXPLAIN] rules=418 clauses=1 screened=1 unscreened=0\n",
            "[RYOQL EXPLAIN] compiled_rules(0): []\n",
            "[RYOQL EXPLAIN] unscreened_rules(0): []\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(0): []\n"
        );
        assert!(
            probe
                .parse_stderr(clauses_lt_rules)
                .error
                .as_deref()
                .is_some_and(|e| e.contains("clauses=1 < rules=418")),
            "clauses < rules must fail closed"
        );
    }

    #[test]
    fn explain_probe_includes_ruf100_for_python_and_reconciles_rule_inventory() {
        let mut probe = ExplainProbe::new();
        let py_args = probe
            .populate_args(
                "python",
                Path::new("/tmp/pack"),
                Path::new("/tmp/repo"),
                Path::new("/tmp/files.list"),
            )
            .to_vec();
        assert!(
            py_args.iter().any(|arg| arg == "--include-ruf100"),
            "python probe must pass --include-ruf100 so all tracked Ruff rules compile"
        );
        let rs_args = probe
            .populate_args(
                "rust",
                Path::new("/tmp/pack"),
                Path::new("/tmp/repo"),
                Path::new("/tmp/files.list"),
            )
            .to_vec();
        assert!(!rs_args.iter().any(|arg| arg == "--include-ruf100"));

        let stderr = concat!(
            "[RYOQL EXPLAIN] rules=2 clauses=3 screened=2 unscreened=1\n",
            "[RYOQL EXPLAIN] compiled_rules(2): [\"R001\", \"R002\"]\n",
            "[RYOQL EXPLAIN] unscreened_rules(1): [\"R001\"]\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(0): []\n"
        );
        let mut metrics = probe.parse_stderr(stderr);
        assert!(metrics.error.is_none(), "{:?}", metrics.error);
        let discovered_three = vec!["R001".to_owned(), "R002".to_owned(), "R003".to_owned()];
        probe.reconcile_inventory(&mut metrics, &discovered_three);
        assert!(
            metrics
                .error
                .as_deref()
                .is_some_and(|e| e.contains("rule inventory mismatch")
                    && e.contains("2")
                    && e.contains("3")),
            "inventory count mismatch must fail closed: {:?}",
            metrics.error
        );

        // Same rule count (2), but different rule name (`R999` instead of `R002`).
        let mut metrics_swap = probe.parse_stderr(stderr);
        let discovered_swapped = vec!["R001".to_owned(), "R999".to_owned()];
        probe.reconcile_inventory(&mut metrics_swap, &discovered_swapped);
        assert!(
            metrics_swap
                .error
                .as_deref()
                .is_some_and(|e| e.contains("compiled_rules name mismatch")
                    && e.contains("R999")
                    && e.contains("R002")),
            "rule name substitution with same count must fail closed: {:?}",
            metrics_swap.error
        );
    }

    #[test]
    fn canonical_packs_respect_pinned_hygiene_ratchet_ceilings() {
        let repo_root = locate_repo_root().expect("locate repo root");
        let adapters_dir = repo_root.join("projects/ryo/crates/languages/providers/adapters");
        let mut auditor = PackAuditor::new();
        let mut reports = Vec::with_capacity(CANONICAL_PACKS.len());
        for pack in &CANONICAL_PACKS {
            let pdir = adapters_dir
                .join(pack.lang_dir)
                .join("benchmarks/linters")
                .join(pack.linter_dir);
            let pack_id = format!("{}/{}", pack.lang_dir, pack.linter_dir);
            let spec = PackSpec {
                pack_id: &pack_id,
                mode: pack.mode,
                pack_dir: &pdir,
                smoke_ext: pack.smoke_ext,
                smoke_content: pack.smoke_content,
            };
            let rep = auditor
                .audit_pack(&spec, None, Duration::from_secs(DEFAULT_TIMEOUT_SECS))
                .expect("static pack audit");
            reports.push(rep);
        }
        assert_eq!(
            PACK_HYGIENE_CEILINGS.len(),
            CANONICAL_PACKS.len(),
            "PACK_HYGIENE_CEILINGS must cover every canonical pack 1:1"
        );
        let violations = check_ratchet_ceilings(&reports);
        assert!(
            violations.is_empty(),
            "pinned pack-hygiene ratchet violations:\n{}",
            violations.join("\n")
        );

        // Verify ratchet catches both Up-Then-Fan-Out and static Unkeyed-Sib regressions (+1).
        let mut regressed = reports.into_iter().next().expect("at least one pack");
        regressed
            .up_then_fanout
            .record_raw("FAKE001", "leaf(name) -> parent");
        regressed
            .static_unkeyed_sib_rules
            .push("FAKE002".to_owned());
        let reg_violations = check_ratchet_ceilings(&[regressed]);
        assert!(
            reg_violations
                .iter()
                .any(|v| v.contains("Up-Then-Fan-Out") && v.contains("exceeded pinned ceiling")),
            "expected Up-Then-Fan-Out ratchet violation, got {reg_violations:?}"
        );
        assert!(
            reg_violations
                .iter()
                .any(|v| v.contains("static Unkeyed-Sib") && v.contains("exceeded pinned ceiling")),
            "expected static Unkeyed-Sib ratchet violation, got {reg_violations:?}"
        );
    }
}
