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
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const DEFAULT_TIMEOUT_SECS: u64 = 30;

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

const LEAF_ANCHOR_KINDS: [&str; 20] = [
    "name",
    "identifier",
    "tuple",
    "member",
    "block-mapping-pair",
    "flow-pair",
    "constant",
    "literal",
    "string",
    "number",
    "plain-scalar",
    "property-identifier",
    "field-identifier",
    "type-identifier",
    "shorthand-property-identifier",
    "key",
    "pair",
    "word",
    "inline-text",
    "token",
];

const FANOUT_FIELD_NAMES: [&str; 29] = [
    "keys",
    "values",
    "body",
    "elts",
    "items",
    "members",
    "pairs",
    "properties",
    "statements",
    "declarations",
    "elements",
    "targets",
    "names",
    "args",
    "children",
    "handlers",
    "attributes",
    "parameters",
    "arguments",
    "expressions",
    "clauses",
    "cases",
    "entries",
    "fields",
    "decorators",
    "imports",
    "exports",
    "specifiers",
    "variants",
];

const SCREEN_PROPS: [&str; 6] = [
    "text",
    "static_name",
    "qualified_name",
    "string_decoded",
    "matches",
    "file",
];

fn is_leaf_anchor(kind: &str) -> bool {
    LEAF_ANCHOR_KINDS.contains(&kind)
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_kind_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// Replace quoted string interiors with ASCII spaces while keeping exact byte length
/// and preserving newlines and quote delimiters.
fn mask_strings(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                out.push(b' ');
                let next_b = bytes[i + 1];
                out.push(if next_b == b'\n' { b'\n' } else { b' ' });
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
                out.push(b'"');
            } else if b == b'\n' {
                out.push(b'\n');
            } else {
                out.push(b' ');
            }
        } else if b == b'"' {
            in_str = true;
            out.push(b'"');
        } else {
            out.push(b);
        }
        i += 1;
    }
    // Outside string literals the original UTF-8 bytes are preserved verbatim; inside string
    // literals every byte is replaced by ASCII space or `\n`, so `out` is always valid UTF-8
    // and has the exact same byte length as `text`.
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

fn split_top_level_statements(text: &str) -> Vec<String> {
    let masked = mask_strings(text);
    let mut stmts = Vec::new();
    let mut depth: usize = 0;
    let mut paren: usize = 0;
    let mut start = 0;
    for (i, b) in masked.bytes().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b';' if depth == 0 && paren == 0 => {
                let stmt = text[start..i].trim();
                if !stmt.is_empty() {
                    stmts.push(stmt.to_owned());
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        stmts.push(tail.to_owned());
    }
    stmts
}

fn find_matching_brace(masked: &str, open_idx: usize) -> Option<usize> {
    let mut depth: usize = 0;
    for (offset, b) in masked[open_idx..].bytes().enumerate() {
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

fn parse_pattern_def(stmt: &str) -> Option<(&str, &str)> {
    let rest = stmt.strip_prefix("pattern")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let rest = rest.trim_start();
    let bytes = rest.as_bytes();
    if bytes.is_empty() || !is_ident_start(bytes[0]) {
        return None;
    }
    let mut end = 1;
    while end < bytes.len() && is_ident_cont(bytes[end]) {
        end += 1;
    }
    let name = &rest[..end];
    let after_name = rest[end..].trim_start();
    let rhs = after_name.strip_prefix('=')?.trim();
    Some((name, rhs))
}

fn starts_with_keyword(s: &str, kw: &str) -> bool {
    let Some(rest) = s.strip_prefix(kw) else {
        return false;
    };
    rest.as_bytes().first().is_none_or(|&b| !is_ident_cont(b))
}

/// Find the byte offset of the first standalone word `where` in `s`.
fn find_word(s: &str, word: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let wlen = word.len();
    let mut pos = 0;
    while pos + wlen <= bytes.len() {
        if let Some(rel) = s[pos..].find(word) {
            let idx = pos + rel;
            let before_ok = idx == 0 || !is_ident_cont(bytes[idx - 1]);
            let after_ok = idx + wlen == bytes.len() || !is_ident_cont(bytes[idx + wlen]);
            if before_ok && after_ok {
                return Some(idx);
            }
            pos = idx + 1;
        } else {
            break;
        }
    }
    None
}

fn strip_leading_binding(head: &str) -> &str {
    let bytes = head.as_bytes();
    if bytes.is_empty() || !is_ident_start(bytes[0]) {
        return head;
    }
    let mut end = 1;
    while end < bytes.len() && is_ident_cont(bytes[end]) {
        end += 1;
    }
    let rest = head[end..].trim_start();
    if let Some(after_colon) = rest.strip_prefix(':') {
        after_colon.trim_start()
    } else {
        head
    }
}

fn extract_head_kinds(
    expr: &str,
    raw_defs: &BTreeMap<String, String>,
    visiting: &mut BTreeSet<String>,
) -> BTreeSet<String> {
    let masked = mask_strings(expr);
    let mut alts = Vec::new();
    let mut depth: usize = 0;
    let mut paren: usize = 0;
    let mut start = 0;
    for (i, b) in masked.bytes().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'|' if depth == 0 && paren == 0 => {
                alts.push(&expr[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    alts.push(&expr[start..]);

    let mut kinds = BTreeSet::new();
    for alt in alts {
        let alt_masked = mask_strings(alt);
        let mut cut = alt.len();
        if let Some(brace_pos) = alt_masked.find('{') {
            cut = cut.min(brace_pos);
        }
        if let Some(where_pos) = find_word(&alt_masked, "where") {
            cut = cut.min(where_pos);
        }
        let mut head = alt[..cut].trim();
        if head.is_empty() {
            continue;
        }
        head = strip_leading_binding(head);
        if let Some(pat_name) = head.strip_prefix('@') {
            let pat_name = pat_name.trim();
            if let Some(rhs) = raw_defs.get(pat_name)
                && !visiting.contains(pat_name)
            {
                visiting.insert(pat_name.to_owned());
                let resolved = extract_head_kinds(rhs, raw_defs, visiting);
                visiting.remove(pat_name);
                kinds.extend(resolved);
            }
            continue;
        }
        if head.starts_with("token ") {
            kinds.insert(String::from("token"));
            continue;
        }
        if let Some(rest) = head.strip_prefix("element ") {
            head = rest.trim_start();
        }
        if head.starts_with("except ") {
            continue;
        }
        if let Some(rest) = head.strip_prefix('"') {
            if let Some(end_q) = rest.find('"')
                && end_q > 0
            {
                kinds.insert(rest[..end_q].to_owned());
            }
        } else {
            let bytes = head.as_bytes();
            if !bytes.is_empty() && is_ident_start(bytes[0]) {
                let mut end = 1;
                while end < bytes.len() && is_kind_cont(bytes[end]) {
                    end += 1;
                }
                kinds.insert(head[..end].to_owned());
            }
        }
    }
    kinds
}

/// Search `s` for a multi-valued child/descendant fan-out indicator (`has`, `contains`, or
/// `<fanout_field>:`) not preceded by `[A-Za-z0-9_-]`.
fn find_fanout_scan_token(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if is_ident_start(bytes[i]) && (i == 0 || !is_kind_cont(bytes[i - 1])) {
            let start = i;
            let mut end = i + 1;
            while end < bytes.len() && is_ident_cont(bytes[end]) {
                end += 1;
            }
            let word = &s[start..end];
            if (word == "has" || word == "contains")
                && (end == bytes.len() || !is_ident_cont(bytes[end]))
            {
                return Some(word.to_owned());
            }
            if FANOUT_FIELD_NAMES.contains(&word) {
                let mut j = end;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b':' {
                    return Some(s[start..=j].trim().to_owned());
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
    None
}

fn find_up_then_fanout(match_stmt: &str, anchor_kinds: &BTreeSet<String>) -> Vec<String> {
    let leaf_hits: Vec<&str> = anchor_kinds
        .iter()
        .map(String::as_str)
        .filter(|k| is_leaf_anchor(k))
        .collect();
    if leaf_hits.is_empty() {
        return Vec::new();
    }
    let masked = mask_strings(match_stmt);
    let Some(first_brace) = masked.find('{') else {
        return Vec::new();
    };
    let Some(close_brace) = find_matching_brace(&masked, first_brace) else {
        return Vec::new();
    };
    let body = &match_stmt[first_brace + 1..close_brace];
    let body_masked = &masked[first_brace + 1..close_brace];
    let bytes = body_masked.as_bytes();

    let mut findings = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if is_ident_start(bytes[i]) && (i == 0 || !is_kind_cont(bytes[i - 1])) {
            let start = i;
            let mut end = i + 1;
            while end < bytes.len() && is_ident_cont(bytes[end]) {
                end += 1;
            }
            let word = &body_masked[start..end];
            if matches!(word, "parent" | "nearest" | "ancestor") {
                let mut pos = end;
                let mut paren: usize = 0;
                let mut brace_open = None;
                while pos < bytes.len() {
                    let b = bytes[pos];
                    if b == b'(' {
                        paren += 1;
                    } else if b == b')' {
                        paren = paren.saturating_sub(1);
                    } else if paren == 0 {
                        if b == b'{' {
                            brace_open = Some(pos);
                            break;
                        }
                        if matches!(b, b',' | b';' | b'}')
                            || body_masked[pos..].starts_with("where")
                        {
                            break;
                        }
                    }
                    pos += 1;
                }
                if let Some(bo) = brace_open
                    && let Some(bc) = find_matching_brace(body_masked, bo)
                {
                    let inner_masked = &body_masked[bo + 1..bc];
                    if let Some(scan_tok) = find_fanout_scan_token(inner_masked) {
                        let target_header = body[start..bo]
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        findings.push(format!(
                            "leaf({}) -> {target_header} {{ ... {scan_tok} ... }}",
                            leaf_hits.join(",")
                        ));
                    }
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
    findings
}

/// Detect `<ident>.<ident> = <ident>.<ident>` in `tail_masked`.
fn has_where_field_equality(tail_masked: &str) -> bool {
    let bytes = tail_masked.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if is_ident_start(bytes[i]) && (i == 0 || !is_ident_cont(bytes[i - 1])) {
            let mut p = i + 1;
            while p < bytes.len() && is_ident_cont(bytes[p]) {
                p += 1;
            }
            if p < bytes.len() && bytes[p] == b'.' {
                p += 1;
                if p < bytes.len() && is_ident_start(bytes[p]) {
                    p += 1;
                    while p < bytes.len() && is_ident_cont(bytes[p]) {
                        p += 1;
                    }
                    while p < bytes.len() && bytes[p].is_ascii_whitespace() {
                        p += 1;
                    }
                    if p < bytes.len() && bytes[p] == b'=' {
                        p += 1;
                        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
                            p += 1;
                        }
                        if p < bytes.len() && is_ident_start(bytes[p]) {
                            p += 1;
                            while p < bytes.len() && is_ident_cont(bytes[p]) {
                                p += 1;
                            }
                            if p < bytes.len() && bytes[p] == b'.' {
                                p += 1;
                                if p < bytes.len() && is_ident_start(bytes[p]) {
                                    return true;
                                }
                            }
                        }
                    }
                }
            }
            i += 1;
        } else {
            i += 1;
        }
    }
    false
}

/// Check if `body_masked[..word_start]` ends with `last `, `first `, or `count(`.
fn preceded_by_bounded_sibling_prefix(before: &str) -> bool {
    let trimmed = before.trim_end();
    if let Some(before_paren) = trimmed.strip_suffix('(') {
        let kw = before_paren.trim_end();
        if let Some(prefix) = kw.strip_suffix("count")
            && prefix.as_bytes().last().is_none_or(|&b| !is_kind_cont(b))
        {
            return true;
        }
        return false;
    }
    // Check trailing whitespace before `after`/`before` for `last` or `first`.
    if trimmed.len() == before.len() {
        return false;
    }
    for kw in ["last", "first"] {
        if let Some(prefix) = trimmed.strip_suffix(kw)
            && prefix.as_bytes().last().is_none_or(|&b| !is_kind_cont(b))
        {
            return true;
        }
    }
    false
}

fn seg_has_by_prop(seg: &str) -> bool {
    let bytes = seg.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if is_ident_start(bytes[i]) && (i == 0 || !is_ident_cont(bytes[i - 1])) {
            let start = i;
            let mut end = i + 1;
            while end < bytes.len() && is_ident_cont(bytes[end]) {
                end += 1;
            }
            if &seg[start..end] == "by" {
                let mut j = end;
                if j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < bytes.len() && is_ident_start(bytes[j]) {
                        return true;
                    }
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
    false
}

fn has_static_unkeyed_sibling_join(match_stmt: &str) -> bool {
    let masked = mask_strings(match_stmt);
    let Some(first_brace) = masked.find('{') else {
        return false;
    };
    let Some(close_brace) = find_matching_brace(&masked, first_brace) else {
        return false;
    };
    let body_masked = &masked[first_brace + 1..close_brace];
    let tail_masked = &masked[close_brace + 1..];
    let has_join_eq = has_where_field_equality(tail_masked);
    let bytes = body_masked.as_bytes();

    let mut i = 0;
    while i < bytes.len() {
        if is_ident_start(bytes[i]) && (i == 0 || !is_kind_cont(bytes[i - 1])) {
            let start = i;
            let mut end = i + 1;
            while end < bytes.len() && is_ident_cont(bytes[end]) {
                end += 1;
            }
            let word = &body_masked[start..end];
            if (word == "after" || word == "before")
                && !preceded_by_bounded_sibling_prefix(&body_masked[..start])
            {
                let rest = &body_masked[end..];
                let mut seg_end = rest.len();
                let mut depth: usize = 0;
                for (idx, b) in rest.bytes().enumerate() {
                    match b {
                        b'{' => depth += 1,
                        b'}' => {
                            if depth == 0 {
                                seg_end = idx;
                                break;
                            }
                            depth -= 1;
                        }
                        b',' if depth == 0 => {
                            seg_end = idx;
                            break;
                        }
                        _ => {}
                    }
                }
                let seg = &rest[..seg_end];
                if !seg_has_by_prop(seg) && !has_join_eq {
                    return true;
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
    false
}

fn has_static_literal_screen(match_stmt: &str) -> bool {
    let bytes = match_stmt.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'.' {
            let start = i + 1;
            if start < bytes.len() && is_ident_start(bytes[start]) {
                let mut end = start + 1;
                while end < bytes.len() && is_ident_cont(bytes[end]) {
                    end += 1;
                }
                let prop = &match_stmt[start..end];
                if SCREEN_PROPS.contains(&prop) {
                    let rest = match_stmt[end..].trim_start();
                    if rest.starts_with('=')
                        || rest.starts_with("starts_with")
                        || rest.starts_with("ends_with")
                        || rest.starts_with("matches")
                    {
                        return true;
                    }
                    if let Some(after_in) = rest.strip_prefix("in")
                        && after_in.starts_with(char::is_whitespace)
                        && after_in.trim_start().starts_with('[')
                    {
                        return true;
                    }
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    false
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

fn parse_explain_stderr(stderr: &str) -> ExplainMetrics {
    let mut metrics = ExplainMetrics::default();
    let mut found_summary = false;
    let mut rules: Option<usize> = None;
    let mut clauses: Option<usize> = None;
    let mut screened: Option<usize> = None;
    let mut unscreened: Option<usize> = None;
    let mut unkeyed_sibs: Option<usize> = None;
    let mut saw_compiled_list = false;
    let mut saw_unscreened_list = false;
    let mut saw_unkeyed_sib_list = false;

    for line in stderr.lines() {
        let Some(rest) = line.split_once("[RYOQL EXPLAIN]").map(|(_, r)| r.trim()) else {
            continue;
        };
        if rest.starts_with("rules=") {
            found_summary = true;
            for tok in rest.split_whitespace() {
                let Some((k, v)) = tok.split_once('=') else {
                    metrics.error = Some(format!(
                        "malformed [RYOQL EXPLAIN] summary token {tok:?} (missing '=')"
                    ));
                    return metrics;
                };
                let Ok(num) = v.parse::<usize>() else {
                    metrics.error = Some(format!(
                        "malformed [RYOQL EXPLAIN] summary token {k}={v} (invalid integer)"
                    ));
                    return metrics;
                };
                match k {
                    "rules" => rules = Some(num),
                    "clauses" => clauses = Some(num),
                    "screened" => screened = Some(num),
                    "unscreened" => unscreened = Some(num),
                    "unkeyed_sibs" => unkeyed_sibs = Some(num),
                    _ => {}
                }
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
                    metrics.error = Some(format!(
                        "malformed [RYOQL EXPLAIN] {key} declared count ({raw_count:?})"
                    ));
                    return metrics;
                };
                match serde_json::from_str::<Vec<String>>(trimmed_list) {
                    Ok(parsed) => {
                        if parsed.len() != declared_count {
                            metrics.error = Some(format!(
                                "[RYOQL EXPLAIN] {key} count mismatch: declared {declared_count}, parsed {}",
                                parsed.len()
                            ));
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
                        metrics.error = Some(format!(
                            "malformed [RYOQL EXPLAIN] {key} list ({trimmed_list}): {err}"
                        ));
                        return metrics;
                    }
                }
            }
        }
    }

    if !found_summary {
        metrics.error = Some(String::from("missing [RYOQL EXPLAIN] output"));
        return metrics;
    }
    let (Some(r), Some(c), Some(s), Some(u)) = (rules, clauses, screened, unscreened) else {
        metrics.error = Some(String::from(
            "incomplete [RYOQL EXPLAIN] summary (requires rules, clauses, screened, unscreened)",
        ));
        return metrics;
    };
    if r == 0 {
        metrics.error = Some(String::from("[RYOQL EXPLAIN] reported rules=0"));
        return metrics;
    }
    if c == 0 {
        metrics.error = Some(format!("[RYOQL EXPLAIN] reported rules={r} with clauses=0"));
        return metrics;
    }
    if c < r {
        metrics.error = Some(format!(
            "[RYOQL EXPLAIN] reported clauses={c} < rules={r} (every compiled rule must have >= 1 clause)"
        ));
        return metrics;
    }
    if s.saturating_add(u) != c {
        metrics.error = Some(format!(
            "[RYOQL EXPLAIN] clause sum mismatch: screened({s}) + unscreened({u}) != clauses({c})"
        ));
        return metrics;
    }
    if !saw_compiled_list || !saw_unscreened_list || !saw_unkeyed_sib_list {
        metrics.error = Some(String::from(
            "missing required [RYOQL EXPLAIN] compiled_rules/unscreened_rules/unkeyed_sib_rules list",
        ));
        return metrics;
    }
    if metrics.compiled_rules.len() != r {
        metrics.error = Some(format!(
            "[RYOQL EXPLAIN] compiled_rules len {} != rules={r}",
            metrics.compiled_rules.len()
        ));
        return metrics;
    }
    if (u > 0) != !metrics.unscreened_rules.is_empty() {
        metrics.error = Some(format!(
            "[RYOQL EXPLAIN] unscreened={u} conflicts with unscreened_rules len {}",
            metrics.unscreened_rules.len()
        ));
        return metrics;
    }
    if let Some(usib) = unkeyed_sibs
        && (usib > 0) != !metrics.unkeyed_sib_rules.is_empty()
    {
        metrics.error = Some(format!(
            "[RYOQL EXPLAIN] unkeyed_sibs={usib} conflicts with unkeyed_sib_rules len {}",
            metrics.unkeyed_sib_rules.len()
        ));
        return metrics;
    }
    metrics.rules = r;
    metrics.clauses = c;
    metrics.screened = s;
    metrics.unscreened = u;
    metrics
}

fn build_explain_probe_args(
    mode: &str,
    pack_dir: &Path,
    repo_root: &Path,
    list_file: &Path,
) -> Vec<String> {
    let mut args = vec![
        String::from("--mode"),
        mode.to_owned(),
        String::from("--pack-dir"),
        pack_dir.display().to_string(),
        String::from("--repo-root"),
        repo_root.display().to_string(),
        String::from("--files-list"),
        list_file.display().to_string(),
        String::from("--workers"),
        String::from("1"),
        String::from("--profile-ryoql"),
    ];
    if mode == "python" {
        args.push(String::from("--include-ruf100"));
    }
    args
}

fn reconcile_explain_inventory(metrics: &mut ExplainMetrics, discovered_rules: &[String]) {
    if metrics.error.is_some() {
        return;
    }
    if metrics.rules != discovered_rules.len() {
        metrics.error = Some(format!(
            "[RYOQL EXPLAIN] rule inventory mismatch: probed rules={} != discovered .ryoql files={}",
            metrics.rules,
            discovered_rules.len()
        ));
        return;
    }
    let expected: BTreeSet<&str> = discovered_rules.iter().map(String::as_str).collect();
    let actual: BTreeSet<&str> = metrics.compiled_rules.iter().map(String::as_str).collect();
    if actual.len() != metrics.compiled_rules.len() {
        metrics.error = Some(format!(
            "[RYOQL EXPLAIN] duplicate rule names in compiled_rules ({} unique of {})",
            actual.len(),
            metrics.compiled_rules.len()
        ));
        return;
    }
    if actual != expected {
        let missing: Vec<&str> = expected.difference(&actual).copied().take(8).collect();
        let extra: Vec<&str> = actual.difference(&expected).copied().take(8).collect();
        metrics.error = Some(format!(
            "[RYOQL EXPLAIN] compiled_rules name mismatch: missing={missing:?} extra={extra:?}"
        ));
        return;
    }
    let unknown_unscreened: Vec<&str> = metrics
        .unscreened_rules
        .iter()
        .map(String::as_str)
        .filter(|name| !expected.contains(*name))
        .take(8)
        .collect();
    if !unknown_unscreened.is_empty() {
        metrics.error = Some(format!(
            "[RYOQL EXPLAIN] unscreened_rules contains unknown rule(s): {unknown_unscreened:?}"
        ));
        return;
    }
    let unknown_unkeyed: Vec<&str> = metrics
        .unkeyed_sib_rules
        .iter()
        .map(String::as_str)
        .filter(|name| !expected.contains(*name))
        .take(8)
        .collect();
    if !unknown_unkeyed.is_empty() {
        metrics.error = Some(format!(
            "[RYOQL EXPLAIN] unkeyed_sib_rules contains unknown rule(s): {unknown_unkeyed:?}"
        ));
    }
}

fn run_explain_probe(
    binary: &Path,
    mode: &str,
    pack_dir: &Path,
    smoke_ext: &str,
    smoke_content: &str,
    timeout: Duration,
) -> ExplainMetrics {
    let Ok(td) = tempfile::tempdir() else {
        return ExplainMetrics {
            error: Some(String::from("failed to create tempdir")),
            ..ExplainMetrics::default()
        };
    };
    let smoke_name = format!("empty.{smoke_ext}");
    if let Err(err) = fs::write(td.path().join(&smoke_name), smoke_content) {
        return ExplainMetrics {
            error: Some(format!("write smoke file: {err}")),
            ..ExplainMetrics::default()
        };
    }
    let list_file = td.path().join("files.list");
    if let Err(err) = fs::write(&list_file, format!("{smoke_name}\n")) {
        return ExplainMetrics {
            error: Some(format!("write files.list: {err}")),
            ..ExplainMetrics::default()
        };
    }
    let args = build_explain_probe_args(mode, pack_dir, td.path(), &list_file);
    match run_child_with_timeout(binary, &args, timeout) {
        Err(err) => ExplainMetrics {
            error: Some(err),
            ..ExplainMetrics::default()
        },
        Ok(ChildOutcome::TimedOut) => ExplainMetrics {
            error: Some(format!("timeout >{}s", timeout.as_secs())),
            ..ExplainMetrics::default()
        },
        Ok(ChildOutcome::Finished { rc, stdout, stderr }) => {
            if rc != 0 {
                let err_src = if !stderr.trim().is_empty() {
                    stderr.trim()
                } else {
                    stdout.trim()
                };
                let last_line = err_src
                    .lines()
                    .last()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("rc={rc}"));
                return ExplainMetrics {
                    error: Some(last_line),
                    ..ExplainMetrics::default()
                };
            }
            parse_explain_stderr(&stderr)
        }
    }
}

struct PackReport {
    pack_id: String,
    mode: String,
    rule_count: usize,
    clause_count: usize,
    explain: Option<ExplainMetrics>,
    unscreened_leaf_rules: Vec<String>,
    up_then_fanout: BTreeMap<String, Vec<String>>,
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

fn discover_query_files(pack_dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let rules_dir = pack_dir.join("rules");
    if !rules_dir.is_dir() {
        return Err(format!(
            "pack rules directory missing: {}",
            rules_dir.display()
        ));
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(&rules_dir)
        .map_err(|err| format!("failed to read {}: {err}", rules_dir.display()))?
    {
        let entry = entry.map_err(|err| err.to_string())?;
        let qfile = entry.path().join("query.ryoql");
        if entry.path().is_dir() && qfile.is_file() {
            let rule_name = entry.file_name().to_string_lossy().into_owned();
            out.push((rule_name, qfile));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn audit_pack(
    pack_id: String,
    mode: String,
    pack_dir: &Path,
    smoke_ext: &str,
    smoke_content: &str,
    binary: Option<&Path>,
    timeout: Duration,
) -> Result<PackReport, String> {
    let rule_files = discover_query_files(pack_dir)?;

    let mut leaf_anchored = BTreeSet::new();
    let mut static_unscreened_leaf = BTreeSet::new();
    let mut up_then_fanout: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut static_unkeyed_sib = BTreeSet::new();
    let mut clause_count = 0_usize;

    for (rule_name, qfile) in &rule_files {
        let text = fs::read_to_string(qfile)
            .map_err(|err| format!("failed to read {}: {err}", qfile.display()))?;
        let stmts = split_top_level_statements(&text);

        let mut raw_defs = BTreeMap::new();
        for stmt in &stmts {
            if let Some((name, rhs)) = parse_pattern_def(stmt) {
                raw_defs.insert(name.to_owned(), rhs.to_owned());
            }
        }
        let mut pat_anchors: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (name, rhs) in &raw_defs {
            let mut visiting = BTreeSet::new();
            visiting.insert(name.clone());
            let kinds = extract_head_kinds(rhs, &raw_defs, &mut visiting);
            pat_anchors.insert(name.clone(), kinds);
        }

        let mut rule_has_leaf = false;
        let mut rule_has_unscreened_leaf = false;
        for stmt in &stmts {
            if !starts_with_keyword(stmt, "match") {
                continue;
            }
            clause_count += 1;
            let after_match = stmt["match".len()..].trim();
            let mut visiting = BTreeSet::new();
            let mut anchor_kinds = extract_head_kinds(after_match, &raw_defs, &mut visiting);
            if anchor_kinds.is_empty()
                && let Some(rest) = after_match.strip_prefix('@')
            {
                let pname = rest
                    .split(|c: char| c.is_whitespace() || c == '{' || c == ';')
                    .next()
                    .unwrap_or("");
                if let Some(resolved) = pat_anchors.get(pname) {
                    anchor_kinds = resolved.clone();
                }
            }

            if anchor_kinds.iter().any(|k| is_leaf_anchor(k)) {
                rule_has_leaf = true;
                if !has_static_literal_screen(stmt) {
                    rule_has_unscreened_leaf = true;
                }
                let utf = find_up_then_fanout(stmt, &anchor_kinds);
                if !utf.is_empty() {
                    up_then_fanout
                        .entry(rule_name.clone())
                        .or_default()
                        .extend(utf);
                }
            }

            if has_static_unkeyed_sibling_join(stmt) {
                static_unkeyed_sib.insert(rule_name.clone());
            }
        }

        if rule_has_leaf {
            leaf_anchored.insert(rule_name.clone());
        }
        if rule_has_unscreened_leaf {
            static_unscreened_leaf.insert(rule_name.clone());
        }
    }

    let mut explain = binary
        .map(|bin| run_explain_probe(bin, &mode, pack_dir, smoke_ext, smoke_content, timeout));
    let discovered_names: Vec<String> = rule_files.iter().map(|(name, _)| name.clone()).collect();
    if let Some(ex) = explain.as_mut() {
        reconcile_explain_inventory(ex, &discovered_names);
    }

    let unscreened_leaf_rules: Vec<String> = if let Some(ex) = &explain
        && ex.error.is_none()
    {
        let unscreened_set: BTreeSet<&str> =
            ex.unscreened_rules.iter().map(String::as_str).collect();
        leaf_anchored
            .iter()
            .filter(|r| unscreened_set.contains(r.as_str()))
            .cloned()
            .collect()
    } else {
        static_unscreened_leaf.into_iter().collect()
    };

    Ok(PackReport {
        pack_id,
        mode,
        rule_count: rule_files.len(),
        clause_count,
        explain,
        unscreened_leaf_rules,
        up_then_fanout,
        static_unkeyed_sib_rules: static_unkeyed_sib.into_iter().collect(),
    })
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

    for rep in reports {
        let (rules, clauses, screened_s, unscreened_s) = match &rep.explain {
            Some(ex) if ex.error.is_none() => {
                any_explain_ok = true;
                tot_screened += ex.screened;
                tot_unscreened += ex.unscreened;
                (
                    ex.rules,
                    ex.clauses,
                    ex.screened.to_string(),
                    ex.unscreened.to_string(),
                )
            }
            Some(_) => (
                rep.rule_count,
                rep.clause_count,
                String::from("ERR"),
                String::from("ERR"),
            ),
            None => (
                rep.rule_count,
                rep.clause_count,
                String::from("—"),
                String::from("—"),
            ),
        };

        let ul_cnt = rep.unscreened_leaf_rules.len();
        let us_cnt = rep.unkeyed_sib_rules().len();
        let utf_cnt = rep.up_then_fanout.len();

        tot_rules += rules;
        tot_clauses += clauses;
        tot_unscreened_leaf += ul_cnt;
        tot_unkeyed_sib += us_cnt;
        tot_utf += utf_cnt;

        let mut flags = Vec::new();
        if let Some(ex) = &rep.explain
            && ex.error.is_some()
        {
            flags.push(String::from("EXPLAIN_ERR"));
        }
        if utf_cnt > 0 {
            flags.push(format!("UP_FANOUT({utf_cnt})"));
        }
        if us_cnt > 0 {
            flags.push(format!("UNKEYED_SIB({us_cnt})"));
        }
        let status = if flags.is_empty() {
            String::from("OK")
        } else {
            flags.join(", ")
        };

        println!(
            "| {} | {} | {rules} | {clauses} | {screened_s} | {unscreened_s} | {ul_cnt} | {us_cnt} | {utf_cnt} | {status} |",
            rep.pack_id, rep.mode
        );
    }

    if reports.len() > 1 {
        let scr_str = if any_explain_ok {
            tot_screened.to_string()
        } else {
            String::from("—")
        };
        let unscr_str = if any_explain_ok {
            tot_unscreened.to_string()
        } else {
            String::from("—")
        };
        println!(
            "| **TOTAL ({} packs)** | — | **{tot_rules}** | **{tot_clauses}** | **{scr_str}** | **{unscr_str}** | **{tot_unscreened_leaf}** | **{tot_unkeyed_sib}** | **{tot_utf}** | — |",
            reports.len()
        );
    }
}

fn print_details(reports: &[PackReport], verbose: bool) {
    for rep in reports {
        let has_explain_err = rep.explain.as_ref().is_some_and(|ex| ex.error.is_some());
        let unkeyed = rep.unkeyed_sib_rules();
        let has_findings = !rep.up_then_fanout.is_empty()
            || !unkeyed.is_empty()
            || (verbose && !rep.unscreened_leaf_rules.is_empty());
        if !has_findings && !has_explain_err {
            continue;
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
                rep.up_then_fanout.len()
            );
            for (rule, items) in &rep.up_then_fanout {
                let mut seen = BTreeSet::new();
                let mut dedup = Vec::new();
                for item in items {
                    if seen.insert(item.as_str()) {
                        dedup.push(item.as_str());
                    }
                }
                let sample: String = dedup.join("; ").chars().take(200).collect();
                println!("  - `{rule}`: {sample}");
            }
        }
        if !unkeyed.is_empty() {
            let shown_len = if verbose {
                unkeyed.len()
            } else {
                unkeyed.len().min(20)
            };
            let shown = unkeyed[..shown_len].join(", ");
            let more = if shown_len == unkeyed.len() {
                String::new()
            } else {
                format!(" ... (+{} more)", unkeyed.len() - shown_len)
            };
            println!(
                "- **Unkeyed sibling join rules ({}):** {shown}{more}",
                unkeyed.len()
            );
        }
        if verbose && !rep.unscreened_leaf_rules.is_empty() {
            println!(
                "- **Unscreened leaf-anchored rules ({}):** {}",
                rep.unscreened_leaf_rules.len(),
                rep.unscreened_leaf_rules.join(", ")
            );
        }
    }
}

/// Pinned per-pack hygiene ratchet ceilings `(pack_id, max_up_then_fanout, max_unkeyed_sib)`.
///
/// Every canonical pack is pinned at its achieved zero-regression watermark so no future rule
/// can accidentally introduce `Up-Then-Fan-Out` or `Unkeyed-Sib` regressions.
const PACK_HYGIENE_CEILINGS: [(&str, usize, usize); 18] = [
    ("bash/shellcheck", 0, 0),
    ("css/stylelint", 0, 0),
    ("elixir/credo", 0, 0),
    ("go/revive", 0, 0),
    ("haskell/hlint", 0, 0),
    ("html/html-validate", 0, 0),
    ("json/eslint-json", 0, 0),
    ("json/vacuum", 0, 0),
    ("markdown/markdownlint", 0, 0),
    ("markdown/vale", 0, 0),
    ("python/ruff", 0, 0),
    ("rust/clippy", 0, 0),
    ("rust/tastemaker", 0, 0),
    ("sql/sqlfluff", 0, 0),
    ("toml/taplo", 0, 0),
    ("typescript/oxlint", 0, 0),
    ("yaml/vacuum", 0, 0),
    ("yaml/yamllint", 0, 0),
];

fn check_ratchet_ceilings(reports: &[PackReport]) -> Vec<String> {
    let ceilings: BTreeMap<&str, (usize, usize)> = PACK_HYGIENE_CEILINGS
        .iter()
        .map(|&(id, max_utf, max_unkeyed)| (id, (max_utf, max_unkeyed)))
        .collect();
    let mut violations = Vec::new();
    for rep in reports {
        let Some(&(max_utf, max_unkeyed)) = ceilings.get(rep.pack_id.as_str()) else {
            violations.push(format!(
                "{}: pack missing from PACK_HYGIENE_CEILINGS ratchet table",
                rep.pack_id
            ));
            continue;
        };
        let utf = rep.up_then_fanout.len();
        if utf > max_utf {
            violations.push(format!(
                "{}: Up-Then-Fan-Out count {utf} exceeded pinned ceiling {max_utf}",
                rep.pack_id
            ));
        }
        let unkeyed = rep.unkeyed_sib_rules().len();
        if unkeyed > max_unkeyed {
            violations.push(format!(
                "{}: Unkeyed-Sib count {unkeyed} exceeded pinned ceiling {max_unkeyed}",
                rep.pack_id
            ));
        }
        if let Some(ex) = &rep.explain
            && let Some(err) = &ex.error
        {
            violations.push(format!("{}: EXPLAIN error ({err})", rep.pack_id));
        }
    }
    violations
}

struct HygieneCli {
    summary: bool,
    strict: bool,
    ratchet: bool,
    verbose: bool,
    static_only: bool,
    pack_dir: Option<PathBuf>,
    mode: Option<String>,
    timeout_secs: u64,
}

fn parse_hygiene_cli(args: &[String]) -> Result<HygieneCli, String> {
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
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let next = |idx: &mut usize| -> Result<String, String> {
            *idx += 1;
            args.get(*idx)
                .cloned()
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        match arg {
            "--summary" => cli.summary = true,
            "--strict" => cli.strict = true,
            "--ratchet" => cli.ratchet = true,
            "--verbose" | "-v" => cli.verbose = true,
            "--static-only" => cli.static_only = true,
            "--pack-dir" => cli.pack_dir = Some(PathBuf::from(next(&mut i)?)),
            "--mode" => cli.mode = Some(next(&mut i)?),
            "--timeout" => {
                let raw = next(&mut i)?;
                cli.timeout_secs = raw
                    .parse::<u64>()
                    .map_err(|err| format!("invalid --timeout {raw}: {err}"))?;
                if cli.timeout_secs == 0 {
                    return Err(String::from("--timeout must be >= 1"));
                }
            }
            "--help" | "-h" => {
                println!(
                    "Usage: e2e-shootout pack-hygiene [--summary] [--strict] [--ratchet] [--verbose|-v] [--static-only] [--pack-dir <dir>] [--mode <mode>] [--timeout <secs>]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown pack-hygiene argument: {other}")),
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
        Some(env::current_exe().map_err(|err| format!("failed to locate current_exe: {err}"))?)
    };
    let timeout = Duration::from_secs(cli.timeout_secs);

    let mut targets: Vec<(String, String, PathBuf, &'static str, &'static str)> = Vec::new();
    if let Some(pack_dir) = &cli.pack_dir {
        if !pack_dir.is_dir() {
            return Err(format!("pack directory not found: {}", pack_dir.display()));
        }
        let mode = cli.mode.clone().unwrap_or_else(|| String::from("python"));
        let (ext, content) = mode_smoke(&mode);
        targets.push((
            pack_dir.display().to_string(),
            mode,
            pack_dir.clone(),
            ext,
            content,
        ));
    } else {
        let repo_root = locate_repo_root()?;
        let adapters_dir = repo_root.join("projects/ryo/crates/languages/providers/adapters");
        for pack in &CANONICAL_PACKS {
            if let Some(ref filter) = cli.mode
                && filter != pack.mode
            {
                continue;
            }
            let pdir = adapters_dir
                .join(pack.lang_dir)
                .join("benchmarks/linters")
                .join(pack.linter_dir);
            if !pdir.is_dir() {
                return Err(format!(
                    "canonical pack directory missing for {}/{}: {}",
                    pack.lang_dir,
                    pack.linter_dir,
                    pdir.display()
                ));
            }
            targets.push((
                format!("{}/{}", pack.lang_dir, pack.linter_dir),
                pack.mode.to_owned(),
                pdir,
                pack.smoke_ext,
                pack.smoke_content,
            ));
        }
    }

    if targets.is_empty() {
        return Err(String::from("no packs matched"));
    }

    let mut reports = Vec::with_capacity(targets.len());
    for (pid, mode, pdir, ext, content) in targets {
        reports.push(audit_pack(
            pid,
            mode,
            &pdir,
            ext,
            content,
            binary.as_deref(),
            timeout,
        )?);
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
            return Err(format!(
                "pack hygiene ratchet failed ({} violation(s))",
                violations.len()
            ));
        }
    }

    if cli.strict {
        let mut violations = Vec::new();
        for rep in &reports {
            if !rep.up_then_fanout.is_empty() {
                violations.push(format!(
                    "{}: {} Up-Then-Fan-Out rule(s)",
                    rep.pack_id,
                    rep.up_then_fanout.len()
                ));
            }
            if !rep.unkeyed_sib_rules().is_empty() {
                violations.push(format!(
                    "{}: {} unkeyed sibling rule(s)",
                    rep.pack_id,
                    rep.unkeyed_sib_rules().len()
                ));
            }
            if let Some(ex) = &rep.explain
                && let Some(err) = &ex.error
            {
                violations.push(format!("{}: EXPLAIN error ({err})", rep.pack_id));
            }
        }
        if !violations.is_empty() {
            eprintln!("\nSTRICT HYGIENE CHECK FAILED:");
            for v in &violations {
                eprintln!("  - {v}");
            }
            return Err(format!(
                "strict pack hygiene failed ({} violation(s))",
                violations.len()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mask_strings_preserves_byte_length_with_utf8() {
        let src = r#"match name { text = "café \"quote\" \n", parent dict { keys: tuple } };"#;
        let masked = mask_strings(src);
        assert_eq!(masked.len(), src.len());
        assert!(!masked.contains("quote"));
        assert!(masked.contains("parent dict"));
    }

    #[test]
    fn detects_up_then_fanout_on_leaf_anchor() {
        let stmt = r#"match t: tuple { parent dict { keys: constant } }"#;
        let defs = BTreeMap::new();
        let mut visiting = BTreeSet::new();
        let kinds = extract_head_kinds(&stmt["match ".len()..], &defs, &mut visiting);
        assert!(kinds.contains("tuple"));
        let hits = find_up_then_fanout(stmt, &kinds);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].contains("keys:"));
    }

    #[test]
    fn unkeyed_sibling_distinguishes_keyed_and_bounded() {
        assert!(has_static_unkeyed_sibling_join(
            "match stmt { after import-stmt }"
        ));
        assert!(!has_static_unkeyed_sibling_join(
            "match member { after member by static_name }"
        ));
        assert!(!has_static_unkeyed_sibling_join(
            "match stmt { last after stmt }"
        ));
        assert!(!has_static_unkeyed_sibling_join(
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
        let m = parse_explain_stderr(stderr);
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
        let m = parse_explain_stderr(stderr);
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
        let bad_rules = concat!(
            "[RYOQL EXPLAIN] rules=bad clauses=88 screened=70 unscreened=18\n",
            "[RYOQL EXPLAIN] compiled_rules(1): [\"R001\"]\n",
            "[RYOQL EXPLAIN] unscreened_rules(1): [\"R001\"]\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(0): []\n"
        );
        assert!(
            parse_explain_stderr(bad_rules)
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
            parse_explain_stderr(bad_clauses)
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
            parse_explain_stderr(missing_key)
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
            parse_explain_stderr(count_mismatch)
                .error
                .as_deref()
                .is_some_and(|e| e.contains("count mismatch")),
            "declared list count mismatch must fail"
        );

        let missing_list = "[RYOQL EXPLAIN] rules=1 clauses=1 screened=1 unscreened=0\n";
        assert!(
            parse_explain_stderr(missing_list)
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
            parse_explain_stderr(zero_clauses)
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
            parse_explain_stderr(clauses_lt_rules)
                .error
                .as_deref()
                .is_some_and(|e| e.contains("clauses=1 < rules=418")),
            "clauses < rules must fail closed"
        );
    }

    #[test]
    fn explain_probe_includes_ruf100_for_python_and_reconciles_rule_inventory() {
        let py_args = build_explain_probe_args(
            "python",
            Path::new("/tmp/pack"),
            Path::new("/tmp/repo"),
            Path::new("/tmp/files.list"),
        );
        assert!(
            py_args.iter().any(|arg| arg == "--include-ruf100"),
            "python probe must pass --include-ruf100 so all tracked Ruff rules compile"
        );
        let rs_args = build_explain_probe_args(
            "rust",
            Path::new("/tmp/pack"),
            Path::new("/tmp/repo"),
            Path::new("/tmp/files.list"),
        );
        assert!(!rs_args.iter().any(|arg| arg == "--include-ruf100"));

        let stderr = concat!(
            "[RYOQL EXPLAIN] rules=2 clauses=3 screened=2 unscreened=1\n",
            "[RYOQL EXPLAIN] compiled_rules(2): [\"R001\", \"R002\"]\n",
            "[RYOQL EXPLAIN] unscreened_rules(1): [\"R001\"]\n",
            "[RYOQL EXPLAIN] unkeyed_sib_rules(0): []\n"
        );
        let mut metrics = parse_explain_stderr(stderr);
        assert!(metrics.error.is_none(), "{:?}", metrics.error);
        let discovered_three = vec!["R001".to_owned(), "R002".to_owned(), "R003".to_owned()];
        reconcile_explain_inventory(&mut metrics, &discovered_three);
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
        let mut metrics_swap = parse_explain_stderr(stderr);
        let discovered_swapped = vec!["R001".to_owned(), "R999".to_owned()];
        reconcile_explain_inventory(&mut metrics_swap, &discovered_swapped);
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
        let mut reports = Vec::with_capacity(CANONICAL_PACKS.len());
        for pack in &CANONICAL_PACKS {
            let pdir = adapters_dir
                .join(pack.lang_dir)
                .join("benchmarks/linters")
                .join(pack.linter_dir);
            let rep = audit_pack(
                format!("{}/{}", pack.lang_dir, pack.linter_dir),
                pack.mode.to_owned(),
                &pdir,
                pack.smoke_ext,
                pack.smoke_content,
                None,
                Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            )
            .expect("static pack audit");
            reports.push(rep);
        }
        let violations = check_ratchet_ceilings(&reports);
        assert!(
            violations.is_empty(),
            "pinned pack-hygiene ratchet violations:\n{}",
            violations.join("\n")
        );

        // Verify ratchet catches a regression if a pack exceeds its pinned ceiling.
        let mut regressed = reports.into_iter().next().expect("at least one pack");
        regressed.up_then_fanout.insert(
            "FAKE001".to_owned(),
            vec!["leaf(name) -> parent".to_owned()],
        );
        let reg_violations = check_ratchet_ceilings(&[regressed]);
        assert!(
            reg_violations
                .iter()
                .any(|v| v.contains("Up-Then-Fan-Out") && v.contains("exceeded pinned ceiling")),
            "expected ratchet violation, got {reg_violations:?}"
        );
    }
}
