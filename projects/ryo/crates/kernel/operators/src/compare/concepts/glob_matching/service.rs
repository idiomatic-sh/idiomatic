//! Compile eligible text globs into one regex set and retain the interpreter for the rest.
use crate::compare::concepts::glob_pattern::service::{class_close, matches};
use crate::compare::concepts::glob_pattern::types::{
    Alternated, AuthoredGlob, GlobIndex, GlobMatch, GlobPiece, GlobRegex, GlobText, OwnedGlobText,
    Subject, TextGlobProgram,
};
use crate::compare::constants::{OPTIONAL_DIRECTORY, REGEX_GROUP, REGEX_STAR, REGEX_START};
use crate::compare::types::PredicateOutcome;
use ryo_symbols::TextBytes;

/// Translate a complete ASCII glob when its semantics can be represented by the set.
fn translate(pattern: GlobText<'_>) -> Option<GlobRegex> {
    let pattern = pattern.0;
    // Globs match the complete published value, including line terminators.
    let mut expression = String::from(REGEX_START.0);
    if !pattern.is_ascii()
        || pattern.contains(['[', '?', '\\'])
        || pattern.contains(OPTIONAL_DIRECTORY.0)
    {
        return None;
    }
    let mut depth = 0_usize;
    for character in pattern.chars() {
        match character {
            '*' => expression.push_str(REGEX_STAR.0),
            '{' => {
                depth += 1;
                expression.push_str(REGEX_GROUP.0);
            }
            '}' if depth > 0 => {
                depth -= 1;
                expression.push(')');
            }
            '}' => return None,
            ',' if depth > 0 => expression.push('|'),
            character => {
                if matches!(
                    character,
                    '\\' | '.'
                        | '+'
                        | '*'
                        | '?'
                        | '('
                        | ')'
                        | '|'
                        | '['
                        | ']'
                        | '{'
                        | '}'
                        | '^'
                        | '$'
                        | '#'
                        | '&'
                        | '-'
                        | '~'
                ) {
                    expression.push('\\');
                }
                expression.push(character);
            }
        }
    }
    expression.push('$');
    (depth == 0).then_some(GlobRegex(expression))
}

/// Longest mandatory byte range available for rejecting an interpreted pattern.
fn required_literal(pattern: GlobText<'_>) -> std::ops::Range<GlobIndex> {
    let text = pattern.0;
    if !text.is_ascii() || text.contains(['{', '}', '\\']) || text.contains(OPTIONAL_DIRECTORY.0) {
        return GlobIndex(0)..GlobIndex(0);
    }
    let joined = Alternated {
        before: GlobPiece(text),
        alternative: GlobPiece::default(),
        after: GlobPiece::default(),
    };
    let mut longest = 0..0;
    let mut start = 0;
    while start < text.len() {
        let end = text
            .get(start..)
            .unwrap_or_default()
            .find(['*', '?', '['])
            .map_or(text.len(), |offset| start + offset);
        if end - start > longest.len() {
            longest = start..end;
        }
        if text.as_bytes().get(end) == Some(&b'[') {
            let Some(class) = class_close(joined, GlobIndex(end)) else {
                return GlobIndex(0)..GlobIndex(0);
            };
            start = class.close.0 + 1;
        } else {
            start = end + 1;
        }
    }
    GlobIndex(longest.start)..GlobIndex(longest.end)
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::GlobBinding for Owner
{
    fn compile_globs<'a>(
        &self,
        patterns: impl IntoIterator<Item = GlobText<'a>>,
    ) -> TextGlobProgram {
        use instrumentation::Instruments as _;
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::compile_globs)).into();
        let start = kit.enter(point);

        let mut interpreted = Vec::new();
        let mut expressions = Vec::new();
        let mut candidates = Vec::new();
        for pattern in patterns {
            if let Some(regex) = translate(pattern) {
                candidates.push(pattern);
                expressions.push(regex.0);
            } else {
                interpreted.push(owned(pattern));
            }
        }
        let compiled = regex::bytes::RegexSet::new(expressions).unwrap_or_else(|_| {
            interpreted.extend(candidates.into_iter().map(owned));
            regex::bytes::RegexSet::empty()
        });
        let program = TextGlobProgram {
            compiled,
            interpreted: interpreted.into(),
        };
        let strategy = match (program.compiled.is_empty(), program.interpreted.is_empty()) {
            (true, true) => stringify!(Empty),
            (true, false) => stringify!(Interpreted),
            (false, true) => stringify!(Compiled),
            (false, false) => stringify!(Mixed),
        };
        kit.outcome(point, strategy.into());
        kit.leave(start, &[]);
        program
    }
}
/// Retain the mandatory literal to cheaply reject misses in the interpreter.
fn owned(pattern: GlobText<'_>) -> OwnedGlobText {
    OwnedGlobText {
        pattern: AuthoredGlob(pattern.0.into()),
        required: required_literal(pattern),
    }
}
/// Evaluate a prepared set in the same character/byte domains as the original branches.
pub(crate) fn holds(program: &TextGlobProgram, value: TextBytes<'_>) -> PredicateOutcome {
    let value = <&[u8]>::from(value);
    if program.compiled.is_match(value) {
        return PredicateOutcome::Holds;
    }
    if program.interpreted.is_empty() {
        return PredicateOutcome::Fails;
    }
    let value = String::from_utf8_lossy(value);
    let matched = program.interpreted.iter().any(|glob| {
        glob.pattern
            .0
            .get(glob.required.start.0..glob.required.end.0)
            .is_some_and(|literal| value.contains(literal))
            && matches(GlobText(&glob.pattern.0), Subject(&value)) == GlobMatch::Matches
    });
    if matched {
        PredicateOutcome::Holds
    } else {
        PredicateOutcome::Fails
    }
}
