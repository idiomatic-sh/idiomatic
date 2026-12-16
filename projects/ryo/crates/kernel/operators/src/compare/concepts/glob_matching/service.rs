//! Compile eligible text globs into one regex set and retain the interpreter for the rest.
use super::interface::GlobMatchingServicePort;
use crate::compare::concepts::glob_pattern::interface::GlobPatternServicePort;
use crate::compare::concepts::glob_pattern::types::{
    GlobMatch, GlobRegex, GlobText, OwnedGlobText, Subject, TextGlobProgram,
};
use crate::compare::constants::{OPTIONAL_DIRECTORY, REGEX_GROUP, REGEX_STAR, REGEX_START};
use crate::compare::types::PredicateOutcome;
use instrumentation::Instruments;
use regex::bytes::RegexSet;
use ryo_symbols::lookup::types::TextBytes;

impl<M: GlobMatchingServicePort> GlobMatchingServicePort for &M {
    fn compile_globs<'a>(
        &self,
        patterns: impl IntoIterator<Item = GlobText<'a>>,
    ) -> TextGlobProgram {
        (**self).compile_globs(patterns)
    }
}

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

/// Bind the worker's observer to glob preparation.
#[derive(Clone)]
pub(super) struct GlobMatchingService<I, P> {
    /// Worker-selected operation recorder.
    kit: I,
    /// Compiler for patterns outside the regex subset.
    patterns: P,
}

impl<I: Instruments, P: GlobPatternServicePort> GlobMatchingService<I, P> {
    /// Keep the selected collaborators for the lifetime of this compiler.
    pub(super) const fn new(kit: I, patterns: P) -> Self {
        Self { kit, patterns }
    }
}

impl<I: Instruments, P: GlobPatternServicePort> GlobMatchingServicePort
    for GlobMatchingService<I, P>
{
    fn compile_globs<'a>(
        &self,
        patterns: impl IntoIterator<Item = GlobText<'a>>,
    ) -> TextGlobProgram {
        let kit = &self.kit;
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
                interpreted.push(self.patterns.prepare_pattern(pattern));
            }
        }
        let compiled = RegexSet::new(expressions).unwrap_or_else(|_| {
            interpreted.extend(
                candidates
                    .into_iter()
                    .map(|pattern| self.patterns.prepare_pattern(pattern)),
            );
            RegexSet::empty()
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

/// A prepared interpreter pattern can run independently of other alternatives.
impl From<OwnedGlobText> for TextGlobProgram {
    fn from(pattern: OwnedGlobText) -> Self {
        Self {
            compiled: RegexSet::empty(),
            interpreted: [pattern].into(),
        }
    }
}

impl TextGlobProgram {
    /// Evaluate a prepared set in the same character/byte domains as the original branches.
    pub(crate) fn holds(&self, value: TextBytes<'_>) -> PredicateOutcome {
        let value = <&[u8]>::from(value);
        if self.compiled.is_match(value) {
            return PredicateOutcome::Holds;
        }
        if self.interpreted.is_empty() {
            return PredicateOutcome::Fails;
        }
        let value = String::from_utf8_lossy(value);
        let matched = self.interpreted.iter().any(|glob| {
            glob.pattern
                .0
                .get(glob.required.start.0..glob.required.end.0)
                .is_some_and(|literal| value.contains(literal))
                && GlobMatch::from((GlobText(&glob.pattern.0), Subject(&value)))
                    == GlobMatch::Matches
        });
        if matched {
            PredicateOutcome::Holds
        } else {
            PredicateOutcome::Fails
        }
    }
}
