//! In-memory fake implementation of `PathGlobsOutboundPort` for unit tests.

use super::super::errors::PathGlobsError;
use super::super::interface::PathGlobsOutboundPort;
use super::super::types::SelectedGlobPaths;
use crate::outbound::path_globs::types::{
    Glob, GlobPathOrdinal, GlobRefusal, GlobSchema, SortedPaths,
};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};

/// Local zero-cost `Instruments` implementation for `path_globs` unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NoopInstruments;

impl Instruments for NoopInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Genuine in-memory fake of [`PathGlobsOutboundPort`] using a simple path-segment matcher.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PathGlobsFake;

/// Compiled list of validated pattern strings owned by [`PathGlobsFake`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FakeCompiledGlobs(Vec<String>);

/// Matches one path segment against a segment pattern supporting `*` and `?` wildcards.
fn match_segment(pattern: &str, text: &str) -> bool {
    let pat: Vec<char> = pattern.chars().collect();
    let chars: Vec<char> = text.chars().collect();
    let mut dp = vec![vec![false; chars.len() + 1_usize]; pat.len() + 1_usize];
    if let Some(first_row) = dp.get_mut(0_usize)
        && let Some(cell) = first_row.get_mut(0_usize)
    {
        *cell = true;
    }
    for i in 1_usize..=pat.len() {
        if pat.get(i - 1_usize) == Some(&'*') {
            let prev = dp
                .get(i - 1_usize)
                .and_then(|row| row.first())
                .copied()
                .unwrap_or(false);
            if let Some(row) = dp.get_mut(i)
                && let Some(cell) = row.first_mut()
            {
                *cell = prev;
            }
        }
        for j in 1_usize..=chars.len() {
            let matched = match pat.get(i - 1_usize) {
                Some(&'*') => {
                    let up = dp
                        .get(i - 1_usize)
                        .and_then(|row| row.get(j))
                        .copied()
                        .unwrap_or(false);
                    let left = dp
                        .get(i)
                        .and_then(|row| row.get(j - 1_usize))
                        .copied()
                        .unwrap_or(false);
                    up || left
                }
                Some(&'?') => dp
                    .get(i - 1_usize)
                    .and_then(|row| row.get(j - 1_usize))
                    .copied()
                    .unwrap_or(false),
                Some(ch) => {
                    chars.get(j - 1_usize) == Some(ch)
                        && dp
                            .get(i - 1_usize)
                            .and_then(|row| row.get(j - 1_usize))
                            .copied()
                            .unwrap_or(false)
                }
                None => false,
            };
            if let Some(row) = dp.get_mut(i)
                && let Some(cell) = row.get_mut(j)
            {
                *cell = matched;
            }
        }
    }
    dp.get(pat.len())
        .and_then(|row| row.get(chars.len()))
        .copied()
        .unwrap_or(false)
}

/// Matches a slash-separated path against a slash-separated glob supporting `**`, `*`, and `?`.
fn match_segments(patterns: &[&str], segments: &[&str]) -> bool {
    match (patterns.first(), segments.first()) {
        (None, None) => true,
        (Some(&"**"), _) => {
            let rest_pat = patterns.get(1_usize..).unwrap_or(&[]);
            if match_segments(rest_pat, segments) {
                return true;
            }
            if let Some(rest_seg) = segments.get(1_usize..) {
                return match_segments(patterns, rest_seg);
            }
            false
        }
        (Some(pat), Some(seg)) => {
            match_segment(pat, seg)
                && match_segments(
                    patterns.get(1_usize..).unwrap_or(&[]),
                    segments.get(1_usize..).unwrap_or(&[]),
                )
        }
        (Some(_), None) | (None, Some(_)) => false,
    }
}

/// Evaluates whether a compiled fake filter matches `path`.
fn fake_matches(compiled: &FakeCompiledGlobs, path: &str, match_empty: bool) -> bool {
    if compiled.0.is_empty() {
        return match_empty;
    }
    let segments: Vec<&str> = path.split('/').collect();
    compiled.0.iter().any(|pattern| {
        let pat_segments: Vec<&str> = pattern.split('/').collect();
        match_segments(&pat_segments, &segments)
    })
}

impl PathGlobsOutboundPort for PathGlobsFake {
    type Compiled = FakeCompiledGlobs;

    fn compile(&self, globs: &[Glob]) -> Result<Self::Compiled, PathGlobsError> {
        let mut patterns = Vec::with_capacity(globs.len());
        for glob in globs {
            self.parse(glob)?;
            patterns.push(glob.as_ref().to_owned());
        }
        Ok(FakeCompiledGlobs(patterns))
    }

    fn parse(&self, glob: &Glob) -> Result<(), PathGlobsError> {
        let text = glob.as_ref();
        if text.contains('[') && !text.contains(']') {
            return Err(PathGlobsError::BadGlob {
                glob: GlobSchema::from(text.to_owned()),
                reason: GlobRefusal::from(String::from("unclosed character class")),
            });
        }
        Ok(())
    }

    fn select(
        &self,
        paths: &SortedPaths,
        includes: &[&Self::Compiled],
        exclude: &Self::Compiled,
        out: &mut SelectedGlobPaths,
    ) {
        out.clear();
        for (index, path) in paths.as_ref().iter().enumerate() {
            let text = path.as_ref();
            let matched_all = includes
                .iter()
                .all(|include| fake_matches(include, text, true));
            let excluded = fake_matches(exclude, text, false);
            if matched_all
                && !excluded
                && let Ok(ordinal) = u32::try_from(index)
            {
                out.push(GlobPathOrdinal::from(ordinal));
            }
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
