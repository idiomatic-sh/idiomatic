//! YAML 1.2 whitespace, indentation tab, BOM, and `#` comment skipping helpers for [`YamlScanner`].

use crate::scanner::YamlScanner;
use crate::scanner_chars::{self, YamlByteClass, YamlMatch};
use crate::syntax::CommentSpan;
use crate::types::{YamlByte, YamlDocumentRegion, YamlLineLead, YamlScanFailure};
use ryo_parser::tree::schema::SourceOffset;

/// Whether `skip_ws_to_eol` consumes tabs alongside spaces.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlTabPolicy {
    /// Consume spaces and tabs.
    SkipTabs,
    /// Consume spaces only (leave tabs for caller).
    SpacesOnly,
}

/// Whether a whitespace character kind appeared before end of line.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum YamlSpacePresence {
    /// None observed.
    Absent,
    /// At least one observed.
    Present,
}

/// Summary of whitespace skipped up to the end of a line.
#[derive(Clone, Copy)]
pub(crate) struct YamlEolWhitespace {
    /// Whether at least one `\t` was skipped.
    pub(crate) found_tabs: YamlSpacePresence,
    /// Whether at least one `' '` was skipped.
    pub(crate) has_yaml_ws: YamlSpacePresence,
}

/// Whether `skip_to_next_token` has encountered an indentation tab inside a block collection.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlIndentTab {
    /// Normal scanning state.
    Clean,
    /// Consumed a tab before column reached active indent; only blanks/comments/breaks may follow.
    SawTab,
}

/// Whether mandatory YAML whitespace after `?` has been satisfied.
#[derive(Clone, Copy, PartialEq, Eq)]
enum YamlSpaceRequirement {
    /// Mandatory whitespace not yet seen.
    Needed,
    /// At least one space or line break was consumed.
    Satisfied,
}

/// Record a `#` comment up to (excluding) the line break.
pub(crate) fn eat_comment(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    let start = scanner.pos;
    scanner.bump_class(YamlByteClass::NonBreak);
    let Ok(start_off) = SourceOffset::try_from(start.0) else {
        return Err(YamlScanFailure::Overflow { byte_len: start });
    };
    let Ok(end_off) = SourceOffset::try_from(scanner.pos.0) else {
        return Err(YamlScanFailure::Overflow {
            byte_len: scanner.pos,
        });
    };
    scanner.buf.comment_spans.push(CommentSpan {
        start: start_off,
        end: end_off,
    });
    Ok(())
}

/// Skip spaces (and optionally tabs) and trailing comments up to the end of line.
#[inline]
pub(crate) fn skip_ws_to_eol_only(
    scanner: &mut YamlScanner<'_, '_>,
    tab_policy: YamlTabPolicy,
) -> Result<(), YamlScanFailure> {
    let YamlEolWhitespace { .. } = skip_ws_to_eol(scanner, tab_policy)?;
    Ok(())
}

/// Skip spaces (and optionally tabs) and trailing comments up to the end of line, returning summary.
pub(crate) fn skip_ws_to_eol(
    scanner: &mut YamlScanner<'_, '_>,
    tab_policy: YamlTabPolicy,
) -> Result<YamlEolWhitespace, YamlScanFailure> {
    let mut found_tabs = YamlSpacePresence::Absent;
    let mut has_yaml_ws = YamlSpacePresence::Absent;
    loop {
        match scanner.peek().0 {
            b' ' => {
                has_yaml_ws = YamlSpacePresence::Present;
                scanner.bump_space_run();
            }
            b'\t' if tab_policy == YamlTabPolicy::SkipTabs => {
                found_tabs = YamlSpacePresence::Present;
                scanner.bump_blank();
            }
            b'#' if found_tabs == YamlSpacePresence::Absent
                && has_yaml_ws == YamlSpacePresence::Absent
                && scanner.col.0 != 0_usize =>
            {
                return Err(scanner.syntax_error(scanner.pos));
            }
            b'#' => eat_comment(scanner)?,
            _ => break,
        }
    }
    Ok(YamlEolWhitespace {
        found_tabs,
        has_yaml_ws,
    })
}

/// Skip YAML whitespace, comments, BOMs outside documents, and line breaks until the next token.
pub(crate) fn skip_to_next_token(scanner: &mut YamlScanner<'_, '_>) -> Result<(), YamlScanFailure> {
    let mut tab_state = YamlIndentTab::Clean;
    loop {
        if tab_state == YamlIndentTab::SawTab {
            match scanner.peek().0 {
                b' ' => scanner.bump_space_run(),
                b'\t' => scanner.bump_blank(),
                b'#' => {
                    eat_comment(scanner)?;
                    tab_state = YamlIndentTab::Clean;
                }
                b'\n' | b'\r' => {
                    scanner.bump_break_in_stream();
                    tab_state = YamlIndentTab::Clean;
                }
                byte if scanner_chars::is_breakz(YamlByte(byte)) == YamlMatch::Matched => break,
                _ => return Err(scanner.syntax_error(scanner.pos)),
            }
            continue;
        }
        match scanner.peek().0 {
            b'\t'
                if scanner.is_within_block() == YamlMatch::Matched
                    && scanner.leading_whitespace == YamlLineLead::WhitespaceOnly
                    && scanner_chars::col_lt_indent(scanner.col, scanner.indent)
                        == YamlMatch::Matched =>
            {
                scanner.bump_blank();
                tab_state = YamlIndentTab::SawTab;
            }
            b' ' => scanner.bump_space_run(),
            b'\t' => scanner.bump_blank(),
            b'\n' | b'\r' => scanner.bump_break_in_stream(),
            b'#' => eat_comment(scanner)?,
            0xEF_u8
                if scanner.in_document == YamlDocumentRegion::Outside
                    && scanner.next_is_bom() == YamlMatch::Matched =>
            {
                scanner.bump_bom();
            }
            _ => break,
        }
    }
    Ok(())
}

/// Skip mandatory YAML whitespace (` `, line breaks, comments) after `?`.
pub(crate) fn skip_yaml_whitespace(
    scanner: &mut YamlScanner<'_, '_>,
) -> Result<(), YamlScanFailure> {
    let mut need_whitespace = YamlSpaceRequirement::Needed;
    loop {
        match scanner.peek().0 {
            b' ' => {
                scanner.bump_blank();
                need_whitespace = YamlSpaceRequirement::Satisfied;
            }
            b'\n' | b'\r' => {
                scanner.bump_break_in_stream();
                need_whitespace = YamlSpaceRequirement::Satisfied;
            }
            b'#' => eat_comment(scanner)?,
            _ => break,
        }
    }
    if need_whitespace == YamlSpaceRequirement::Needed {
        Err(scanner.syntax_error(scanner.pos))
    } else {
        Ok(())
    }
}
