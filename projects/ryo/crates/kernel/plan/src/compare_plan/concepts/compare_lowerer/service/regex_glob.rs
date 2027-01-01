//! Leaf glob-to-regex translation and single/set regex compilation validation.

use super::super::super::super::errors::ComparePlanError;
use super::super::constants::{
    GLOB_ANY_CHARS, GLOB_ANY_DIR, GLOB_GROUP_OPEN, GLOB_SEG_CHARS, GLOB_SINGLE_CHAR,
};
use super::super::schema::{PlanCanonText, PlanTextBuf, PlanTextSlice};
use super::super::types::PatternValidationCache;
use regex_syntax::ParserBuilder as RegexParserBuilder;
use ryo_relations::description::types::WordText;

/// Append one anchored glob regex (`^...$`) into `out`.
pub(super) fn append_glob(out: &mut PlanTextBuf, glob: PlanTextSlice<'_>) {
    out.0.push('^');
    let bytes = glob.0.as_bytes();
    let mut pos = 0_usize;
    let mut brace_depth = 0_usize;
    while let Some(&byte) = bytes.get(pos) {
        match byte {
            b'*' => {
                if bytes.get(pos + 1_usize) == Some(&b'*') {
                    if bytes.get(pos + 2_usize) == Some(&b'/') {
                        out.0.push_str(GLOB_ANY_DIR);
                        pos += 3_usize;
                    } else {
                        out.0.push_str(GLOB_ANY_CHARS);
                        pos += 2_usize;
                    }
                } else {
                    out.0.push_str(GLOB_SEG_CHARS);
                    pos += 1_usize;
                }
            }
            b'?' => {
                out.0.push_str(GLOB_SINGLE_CHAR);
                pos += 1_usize;
            }
            b'{' => {
                brace_depth += 1_usize;
                out.0.push_str(GLOB_GROUP_OPEN);
                pos += 1_usize;
            }
            b'}' if brace_depth > 0_usize => {
                brace_depth -= 1_usize;
                out.0.push(')');
                pos += 1_usize;
            }
            b',' if brace_depth > 0_usize => {
                out.0.push('|');
                pos += 1_usize;
            }
            b'.' | b'+' | b'(' | b')' | b'|' | b'^' | b'$' | b'[' | b']' | b'\\' => {
                out.0.push('\\');
                out.0.push(char::from(byte));
                pos += 1_usize;
            }
            _ => {
                if let Some(ch) = glob.0.get(pos..).and_then(|rest| rest.chars().next()) {
                    out.0.push(ch);
                    pos += ch.len_utf8();
                } else {
                    pos += 1_usize;
                }
            }
        }
    }
    out.0.push('$');
}

/// Convert a wildcard glob pattern (`*`, `**`, `?`, `{a,b}`) into an anchored regex `WordText`.
pub(super) fn glob_to_regex_word(glob: &WordText) -> WordText {
    let mut buf = PlanTextBuf(String::with_capacity(
        glob.as_ref()
            .len()
            .saturating_mul(2_usize)
            .saturating_add(2_usize),
    ));
    append_glob(&mut buf, PlanTextSlice(glob.as_ref()));
    WordText::from(buf.0)
}

/// Verify that a UTF-8 text regex parses cleanly under `regex_syntax`.
fn check_text_regex(pattern: PlanTextSlice<'_>) -> Result<(), ComparePlanError> {
    if let Err(err) = RegexParserBuilder::new().build().parse(pattern.0) {
        drop(err);
        return Err(ComparePlanError::InvalidRegex(WordText::from(pattern.0)));
    }
    Ok(())
}

/// Verify that a byte regex parses cleanly under `regex_syntax` with raw-byte mode enabled.
fn check_byte_regex(pattern: PlanTextSlice<'_>) -> Result<(), ComparePlanError> {
    if let Err(err) = RegexParserBuilder::new()
        .utf8(false)
        .build()
        .parse(pattern.0)
    {
        drop(err);
        return Err(ComparePlanError::InvalidRegex(WordText::from(pattern.0)));
    }
    Ok(())
}

/// Verify that a single glob parses cleanly after translation to regex source.
fn check_glob_pattern(glob: PlanTextSlice<'_>) -> Result<(), ComparePlanError> {
    let mut buf = PlanTextBuf(String::with_capacity(
        glob.0.len().saturating_mul(2_usize).saturating_add(2_usize),
    ));
    append_glob(&mut buf, glob);
    if let Err(err) = RegexParserBuilder::new().build().parse(buf.0.as_str()) {
        drop(err);
        return Err(ComparePlanError::InvalidRegex(WordText::from(glob.0)));
    }
    Ok(())
}

impl PatternValidationCache {
    /// Verify that a UTF-8 text regex parses cleanly under `regex_syntax`, caching valid patterns.
    pub(super) fn validate_text_regex(
        &mut self,
        pattern: PlanTextSlice<'_>,
    ) -> Result<(), ComparePlanError> {
        if self.verified_text_regexes.contains(pattern.0) {
            return Ok(());
        }
        check_text_regex(pattern)?;
        self.verified_text_regexes
            .extend([PlanCanonText(Box::from(pattern.0))]);
        Ok(())
    }

    /// Verify that a byte regex parses cleanly under `regex_syntax`, caching valid patterns.
    pub(super) fn validate_byte_regex(
        &mut self,
        pattern: PlanTextSlice<'_>,
    ) -> Result<(), ComparePlanError> {
        if self.verified_byte_regexes.contains(pattern.0) {
            return Ok(());
        }
        check_byte_regex(pattern)?;
        self.verified_byte_regexes
            .extend([PlanCanonText(Box::from(pattern.0))]);
        Ok(())
    }

    /// Verify that a single glob compiles cleanly after translation to regex source, caching valid globs.
    pub(super) fn validate_glob_pattern(
        &mut self,
        glob: PlanTextSlice<'_>,
    ) -> Result<(), ComparePlanError> {
        if self.verified_globs.contains(glob.0) {
            return Ok(());
        }
        check_glob_pattern(glob)?;
        self.verified_globs
            .extend([PlanCanonText(Box::from(glob.0))]);
        Ok(())
    }

    /// Verify that a set of glob patterns compiles cleanly as one alternation regex.
    pub(super) fn validate_glob_set(&mut self, globs: &[WordText]) -> Result<(), ComparePlanError> {
        if globs.is_empty() {
            return Ok(());
        }
        let estimated: usize = globs
            .iter()
            .map(|glob| {
                glob.as_ref()
                    .len()
                    .saturating_mul(2_usize)
                    .saturating_add(3_usize)
            })
            .sum();
        let mut out = PlanTextBuf(String::with_capacity(estimated.saturating_add(4_usize)));
        out.0.push_str(GLOB_GROUP_OPEN);
        for (idx, glob) in globs.iter().enumerate() {
            if idx > 0_usize {
                out.0.push('|');
            }
            append_glob(&mut out, PlanTextSlice(glob.as_ref()));
        }
        out.0.push(')');
        self.validate_text_regex(PlanTextSlice(out.0.as_str()))
    }
}
