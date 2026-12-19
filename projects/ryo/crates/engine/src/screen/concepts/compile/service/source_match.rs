//! Monotone unanchored file-bytes witness extraction for `source-matches` operators.
use crate::screen::concepts::word_patterns::types::PatternText;
use regex::bytes::Regex;
use ryo_operators::operands::types::OptionalColumn::{Unwritten, Written};
use ryo_operators::operator_catalog::types::SourceMatchesArguments;
use ryo_tree::tree_read::types::Presence;

/// Validates `source-matches` output column combinations identically to the operator kernel.
#[must_use = "Skip SourceBytesMatch witness when output arguments would fault."]
pub(super) fn outputs_valid(arguments: &SourceMatchesArguments) -> Presence {
    let has_capture = matches!(arguments.capture, Written(_));
    let capture_out = matches!(arguments.capture_output, Written(_));
    let capture_text = matches!(arguments.capture_text_output, Written(_));
    let capture_line = matches!(arguments.capture_line_output, Written(_));
    if has_capture && !capture_out {
        return Presence::Absent;
    }
    if (capture_text || capture_line || capture_out) && !has_capture {
        return Presence::Absent;
    }
    if capture_line && matches!(arguments.base_line, Unwritten) {
        return Presence::Absent;
    }
    Presence::Present
}

/// Parses a `(?...)` flag prefix starting immediately after `(?`, returning the byte index
/// after the closing `)` or `:` and whether `x` (extended mode) was seen.
enum FlagScan {
    /// Clean non-extended flag group ending at byte offset `after` (pointing past `)` or `:`).
    Clean {
        /// Byte offset immediately following the closing `)` or `:`.
        after: usize,
        /// `Present` when the flags scope a sub-group (`(?flags:...)`), `Absent` for inline `(?flags)`.
        scoped: Presence,
    },
    /// Extended mode (`x`), comment, or unrecognized syntax — abort conservatively.
    Unsupported,
}

/// Scans an inline flag sequence starting at `bytes[pos..]` (immediately after `(?`).
fn scan_inline_flags(bytes: &[u8], mut pos: usize) -> FlagScan {
    while let Some(&byte) = bytes.get(pos) {
        match byte {
            b'i' | b'm' | b's' | b'U' | b'u' | b'R' | b'-' => pos += 1_usize,
            b')' => {
                return FlagScan::Clean {
                    after: pos + 1_usize,
                    scoped: Presence::Absent,
                };
            }
            b':' => {
                return FlagScan::Clean {
                    after: pos + 1_usize,
                    scoped: Presence::Present,
                };
            }
            _ => return FlagScan::Unsupported,
        }
    }
    FlagScan::Unsupported
}

/// Destination mode for [`skip_char_class`]: scan only or copy verbatim into a buffer.
enum ClassCopy<'a> {
    /// Advance past the character class without copying.
    Skip,
    /// Copy the character class verbatim into the output buffer.
    Write(&'a mut String),
}

/// Advances `pos` past a `[...]` character class (starting at the opening `[`), copying verbatim
/// when `dest` is [`ClassCopy::Write`]. Returns the byte index past the matching `]`, or `None` if malformed.
fn skip_char_class(pattern: &str, start: usize, mut dest: ClassCopy<'_>) -> Option<usize> {
    let bytes = pattern.as_bytes();
    let mut pos = start;
    let mut depth = 0_usize;
    let mut first_in_class = false;
    while pos < bytes.len() {
        let byte = *bytes.get(pos)?;
        if byte == b'\\' {
            let next_start = pos + 1_usize;
            let ch = pattern.get(next_start..)?.chars().next()?;
            let end = next_start + ch.len_utf8();
            if let ClassCopy::Write(buf) = &mut dest {
                buf.push_str(pattern.get(pos..end)?);
            }
            pos = end;
            first_in_class = false;
            continue;
        }
        if byte == b'[' {
            if let ClassCopy::Write(buf) = &mut dest {
                buf.push('[');
            }
            depth += 1_usize;
            pos += 1_usize;
            if bytes.get(pos) == Some(&b'^') {
                if let ClassCopy::Write(buf) = &mut dest {
                    buf.push('^');
                }
                pos += 1_usize;
            }
            first_in_class = true;
            continue;
        }
        if byte == b']' && !first_in_class {
            if let ClassCopy::Write(buf) = &mut dest {
                buf.push(']');
            }
            pos += 1_usize;
            depth = depth.saturating_sub(1_usize);
            if depth == 0_usize {
                return Some(pos);
            }
            continue;
        }
        let ch = pattern.get(pos..)?.chars().next()?;
        let end = pos + ch.len_utf8();
        if let ClassCopy::Write(buf) = &mut dest {
            buf.push_str(pattern.get(pos..end)?);
        }
        pos = end;
        first_in_class = false;
    }
    None
}

/// Replaces every zero-width assertion outside `[...]` with `(?:)` so that any match on any
/// sub-slice implies a match on the full file byte slice.
fn unanchor_pattern(pattern: &str) -> Option<String> {
    let bytes = pattern.as_bytes();
    let mut out = String::with_capacity(pattern.len().saturating_add(16_usize));
    let mut pos = 0_usize;
    while pos < bytes.len() {
        let byte = *bytes.get(pos)?;
        if byte == b'\\' {
            let next_pos = pos + 1_usize;
            let next_ch = pattern.get(next_pos..)?.chars().next()?;
            match next_ch {
                'A' | 'z' => {
                    out.push_str("(?:)");
                    pos = next_pos + 1_usize;
                }
                'b' | 'B' => {
                    out.push_str("(?:)");
                    let after_b = next_pos + 1_usize;
                    if bytes.get(after_b) == Some(&b'{') {
                        let tail = pattern.get(after_b..)?;
                        let close = tail.find('}')?;
                        pos = after_b + close + 1_usize;
                    } else {
                        pos = after_b;
                    }
                }
                _ => {
                    let end = next_pos + next_ch.len_utf8();
                    out.push_str(pattern.get(pos..end)?);
                    pos = end;
                }
            }
            continue;
        }
        if byte == b'[' {
            pos = skip_char_class(pattern, pos, ClassCopy::Write(&mut out))?;
            continue;
        }
        if byte == b'^' || byte == b'$' {
            out.push_str("(?:)");
            pos += 1_usize;
            continue;
        }
        if byte == b'(' && bytes.get(pos + 1_usize) == Some(&b'?') {
            let after_q = pos + 2_usize;
            if bytes.get(after_q) == Some(&b'P') && bytes.get(after_q + 1_usize) == Some(&b'<') {
                let tail = pattern.get(after_q + 2_usize..)?;
                let close = tail.find('>')?;
                let end = after_q + 2_usize + close + 1_usize;
                out.push_str(pattern.get(pos..end)?);
                pos = end;
                continue;
            }
            if bytes.get(after_q) == Some(&b'<') {
                let tail = pattern.get(after_q + 1_usize..)?;
                let close = tail.find('>')?;
                let end = after_q + 1_usize + close + 1_usize;
                out.push_str(pattern.get(pos..end)?);
                pos = end;
                continue;
            }
            match scan_inline_flags(bytes, after_q) {
                FlagScan::Clean { after, .. } => {
                    out.push_str(pattern.get(pos..after)?);
                    pos = after;
                    continue;
                }
                FlagScan::Unsupported => return None,
            }
        }
        let ch = pattern.get(pos..)?.chars().next()?;
        let end = pos + ch.len_utf8();
        out.push_str(pattern.get(pos..end)?);
        pos = end;
    }
    Some(out)
}

/// Extracts the body of named capture group `target_name` when no scoped flag group wraps it,
/// prepending any top-level `(?flags)` prefixes seen before the capture.
fn extract_named_capture(pattern: &str, target_name: &str) -> Option<String> {
    let bytes = pattern.as_bytes();
    let mut pos = 0_usize;
    let mut top_flags = String::new();
    let mut paren_depth = 0_usize;
    while pos < bytes.len() {
        let byte = *bytes.get(pos)?;
        if byte == b'\\' {
            let next_pos = pos + 1_usize;
            let ch = pattern.get(next_pos..)?.chars().next()?;
            pos = next_pos + ch.len_utf8();
            continue;
        }
        if byte == b'[' {
            pos = skip_char_class(pattern, pos, ClassCopy::Skip)?;
            continue;
        }
        if byte == b')' {
            paren_depth = paren_depth.saturating_sub(1_usize);
            pos += 1_usize;
            continue;
        }
        if byte == b'(' {
            if bytes.get(pos + 1_usize) == Some(&b'?') {
                let after_q = pos + 2_usize;
                let name_start = if bytes.get(after_q) == Some(&b'P')
                    && bytes.get(after_q + 1_usize) == Some(&b'<')
                {
                    Some(after_q + 2_usize)
                } else if bytes.get(after_q) == Some(&b'<') {
                    Some(after_q + 1_usize)
                } else {
                    None
                };
                if let Some(ns) = name_start {
                    let tail = pattern.get(ns..)?;
                    let close = tail.find('>')?;
                    let name = tail.get(..close)?;
                    let body_start = ns + close + 1_usize;
                    if name == target_name {
                        let body_end = find_matching_paren(pattern, body_start)?;
                        let body = pattern.get(body_start..body_end)?;
                        let mut combined =
                            String::with_capacity(top_flags.len().saturating_add(body.len()));
                        combined.push_str(&top_flags);
                        combined.push_str(body);
                        return Some(combined);
                    }
                    paren_depth += 1_usize;
                    pos = body_start;
                    continue;
                }
                match scan_inline_flags(bytes, after_q) {
                    FlagScan::Clean {
                        after,
                        scoped: Presence::Absent,
                    } => {
                        if paren_depth == 0_usize {
                            top_flags.push_str(pattern.get(pos..after)?);
                        } else {
                            return None;
                        }
                        pos = after;
                        continue;
                    }
                    FlagScan::Clean {
                        after,
                        scoped: Presence::Present,
                    } => {
                        // Only allow plain non-capturing `(?:...)` without flag modifiers.
                        if after != after_q + 1_usize {
                            return None;
                        }
                        paren_depth += 1_usize;
                        pos = after;
                        continue;
                    }
                    FlagScan::Unsupported => return None,
                }
            }
            paren_depth += 1_usize;
            pos += 1_usize;
            continue;
        }
        let ch = pattern.get(pos..)?.chars().next()?;
        pos += ch.len_utf8();
    }
    None
}

/// Finds the byte index of the `)` closing a group whose body starts at `body_start`.
fn find_matching_paren(pattern: &str, body_start: usize) -> Option<usize> {
    let bytes = pattern.as_bytes();
    let mut pos = body_start;
    let mut depth = 1_usize;
    while pos < bytes.len() {
        let byte = *bytes.get(pos)?;
        if byte == b'\\' {
            let next_pos = pos + 1_usize;
            let ch = pattern.get(next_pos..)?.chars().next()?;
            pos = next_pos + ch.len_utf8();
            continue;
        }
        if byte == b'[' {
            pos = skip_char_class(pattern, pos, ClassCopy::Skip)?;
            continue;
        }
        if byte == b'(' {
            depth += 1_usize;
            pos += 1_usize;
            continue;
        }
        if byte == b')' {
            depth -= 1_usize;
            if depth == 0_usize {
                return Some(pos);
            }
            pos += 1_usize;
            continue;
        }
        let ch = pattern.get(pos..)?.chars().next()?;
        pos += ch.len_utf8();
    }
    None
}

/// Derives a sound, non-vacuous, unanchored byte-regex witness for `arguments` when possible.
#[must_use = "Compile the returned PatternText into PatternKey::SourceBytes for file-bytes screening."]
pub(in crate::screen::concepts::compile) fn derive_source_bytes_witness(
    arguments: &SourceMatchesArguments,
) -> Option<PatternText> {
    if outputs_valid(arguments) != Presence::Present {
        return None;
    }
    let raw = arguments.pattern.as_ref();
    let full_re = Regex::new(raw).ok()?;
    if let Written(cap_name) = &arguments.capture {
        let target = cap_name.as_ref();
        if !full_re.capture_names().any(|name| name == Some(target)) {
            return None;
        }
        if let Some(cap_body) = extract_named_capture(raw, target)
            && let Some(unanchored) = unanchor_pattern(&cap_body)
            && let Ok(witness_re) = Regex::new(&unanchored)
            && !witness_re.is_match(b"")
        {
            return Some(PatternText(unanchored.into_boxed_str()));
        }
    }
    let unanchored = unanchor_pattern(raw)?;
    let witness_re = Regex::new(&unanchored).ok()?;
    if witness_re.is_match(b"") {
        return None;
    }
    Some(PatternText(unanchored.into_boxed_str()))
}
