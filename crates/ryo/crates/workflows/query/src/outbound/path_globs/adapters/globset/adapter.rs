//! Fast literal binary-search, prefix range, and `globset::GlobSet` implementation of
//! [`PathGlobsPort`].

use super::constants::{
    GLOB_META_CHARS, PATH_SEPARATOR, PREFIX_DISALLOWED_CHARS, PREFIX_STOP_CHARS,
};
use super::types::{CompiledPathGlobs, EmptyMatchPolicy};
use crate::outbound::corpus::types::ListedNumber;
use crate::outbound::path_globs::errors::PathGlobsError;
use crate::outbound::path_globs::interface::PathGlobsPort;
use crate::outbound::path_globs::types::{
    Glob, GlobRefusal, GlobSchema, PathGlobsCount, PathGlobsOutcome, PathGlobsPoint,
};
use globset::{GlobBuilder, GlobSetBuilder};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::FilePath;
use std::ops::Range;

/// `PathGlobsPort` adapter combining literal binary search, prefix narrowing, and `globset`.
#[derive(Debug)]
pub(crate) struct PathGlobsGlobsetAdapter<I> {
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> PathGlobsGlobsetAdapter<I> {
    /// Builds a `globset` path-globs adapter with measuring `instruments`.
    #[must_use = "use the constructed globset adapter as a PathGlobsPort"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Estimates the path-comparison cost of running two binary searches per prefix range.
fn range_search_cost(range_count: usize, path_count: usize) -> usize {
    let depth = usize::try_from(path_count.max(1_usize).ilog2())
        .unwrap_or(0_usize)
        .saturating_add(1_usize);
    range_count.saturating_mul(2_usize.saturating_mul(depth))
}

/// Extracts sorted, non-overlapping fixed prefixes when every pattern permits safe prefix bounds.
fn extract_prefixes(globs: &[Glob]) -> Option<Vec<Box<str>>> {
    if !cfg!(unix) || globs.is_empty() {
        return None;
    }
    let mut prefixes = Vec::<Box<str>>::with_capacity(globs.len());
    for glob in globs {
        let pattern = glob.as_ref();
        if pattern.contains(PREFIX_DISALLOWED_CHARS) {
            return None;
        }
        let prefix = pattern
            .split(PREFIX_STOP_CHARS)
            .next()
            .unwrap_or_default()
            .trim_end_matches(PATH_SEPARATOR);
        if prefix.is_empty() {
            return None;
        }
        prefixes.push(Box::<str>::from(prefix));
    }
    prefixes.sort_unstable();
    let mut distinct: Vec<Box<str>> = Vec::with_capacity(prefixes.len());
    for prefix in prefixes {
        if !distinct
            .last()
            .is_some_and(|prior| prefix.starts_with(prior.as_ref()))
        {
            distinct.push(prefix);
        }
    }
    Some(distinct)
}

/// Returns whether `filter` matches `path` under `empty_policy`.
fn filter_matches(filter: &CompiledPathGlobs, path: &str, empty_policy: EmptyMatchPolicy) -> bool {
    let match_empty = matches!(empty_policy, EmptyMatchPolicy::MatchAll);
    match filter {
        CompiledPathGlobs::Literals(literals) if literals.is_empty() => match_empty,
        CompiledPathGlobs::Literals(literals) => literals
            .binary_search_by(|item| item.as_ref().cmp(path))
            .is_ok(),
        CompiledPathGlobs::Patterns { set, .. } => {
            (match_empty && set.is_empty()) || set.is_match(path)
        }
    }
}

/// Returns non-empty sorted literal candidates when `filter` is a literal-only set.
fn literal_candidates(filter: &CompiledPathGlobs) -> Option<&[Box<str>]> {
    match filter {
        CompiledPathGlobs::Literals(literals) if !literals.is_empty() => Some(literals.as_slice()),
        CompiledPathGlobs::Literals(_) | CompiledPathGlobs::Patterns { .. } => None,
    }
}

/// Computes sorted candidate index ranges in `paths` when `filter` has cheaper prefix bounds.
fn prefix_ranges(filter: &CompiledPathGlobs, paths: &[FilePath]) -> Option<Vec<Range<usize>>> {
    let CompiledPathGlobs::Patterns { prefixes, .. } = filter else {
        return None;
    };
    if prefixes.is_empty() || range_search_cost(prefixes.len(), paths.len()) >= paths.len() {
        return None;
    }
    let ranges: Vec<Range<usize>> = prefixes
        .iter()
        .map(|prefix| {
            let start = paths.partition_point(|path| path.as_ref() < prefix.as_ref());
            let tail_len = paths.get(start..).map_or(0_usize, |tail| {
                tail.partition_point(|path| path.as_ref().starts_with(prefix.as_ref()))
            });
            start..start.saturating_add(tail_len)
        })
        .collect();
    Some(ranges)
}

/// Tests whether `path` satisfies every compiled include filter and avoids `exclude`.
fn path_admitted(path: &str, includes: &[&CompiledPathGlobs], exclude: &CompiledPathGlobs) -> bool {
    includes
        .iter()
        .all(|include| filter_matches(include, path, EmptyMatchPolicy::MatchAll))
        && !filter_matches(exclude, path, EmptyMatchPolicy::MatchNone)
}

/// Selects matching path ordinals into `out` using literal probes, prefix ranges, or linear scan.
fn select_indices(
    paths: &[FilePath],
    includes: &[&CompiledPathGlobs],
    exclude: &CompiledPathGlobs,
    out: &mut Vec<ListedNumber>,
) {
    out.clear();
    if paths.is_empty() {
        return;
    }

    let smallest_literals = includes
        .iter()
        .filter_map(|include| literal_candidates(include))
        .min_by_key(|literals| literals.len());

    if let Some(literals) = smallest_literals
        && literals.len() < paths.len()
    {
        for literal in literals {
            let needle = literal.as_ref();
            if !path_admitted(needle, includes, exclude) {
                continue;
            }
            let start = paths.partition_point(|candidate| candidate.as_ref() < needle);
            if let Some(tail) = paths.get(start..) {
                for (offset, candidate) in tail.iter().enumerate() {
                    if candidate.as_ref() != needle {
                        break;
                    }
                    let index = start.saturating_add(offset);
                    if let Ok(ordinal) = u32::try_from(index) {
                        out.push(ListedNumber::from(ordinal));
                    }
                }
            }
        }
        return;
    }

    let best_ranges = includes
        .iter()
        .filter_map(|include| prefix_ranges(include, paths))
        .min_by_key(|ranges| ranges.iter().map(Range::len).sum::<usize>());

    if let Some(ranges) = best_ranges {
        let total_candidates: usize = ranges.iter().map(Range::len).sum();
        if total_candidates.saturating_add(range_search_cost(ranges.len(), paths.len()))
            < paths.len()
        {
            let mut last_end = 0_usize;
            for range in ranges {
                let start = range.start.max(last_end);
                if start >= range.end {
                    continue;
                }
                last_end = range.end;
                if let Some(slice) = paths.get(start..range.end) {
                    for (offset, candidate) in slice.iter().enumerate() {
                        if path_admitted(candidate.as_ref(), includes, exclude)
                            && let Ok(ordinal) = u32::try_from(start.saturating_add(offset))
                        {
                            out.push(ListedNumber::from(ordinal));
                        }
                    }
                }
            }
            return;
        }
    }

    for (index, candidate) in paths.iter().enumerate() {
        if path_admitted(candidate.as_ref(), includes, exclude)
            && let Ok(ordinal) = u32::try_from(index)
        {
            out.push(ListedNumber::from(ordinal));
        }
    }
}

impl<I: Instruments> PathGlobsPort for PathGlobsGlobsetAdapter<I> {
    type Compiled = CompiledPathGlobs;

    fn compile(&self, globs: &[Glob]) -> Result<Self::Compiled, PathGlobsError> {
        let start = self.instruments.enter(PathGlobsPoint::Compile.into());
        let globs_count = u64::try_from(globs.len()).unwrap_or(u64::MAX);
        let result = if cfg!(unix)
            && globs.iter().all(|glob| {
                let text = glob.as_ref();
                !text.is_empty() && !text.contains(GLOB_META_CHARS)
            }) {
            let mut literals: Vec<Box<str>> = globs
                .iter()
                .map(|glob| Box::<str>::from(glob.as_ref()))
                .collect();
            literals.sort_unstable();
            literals.dedup();
            Ok(CompiledPathGlobs::Literals(literals))
        } else {
            let mut builder = GlobSetBuilder::new();
            let mut build_result = Ok(());
            for glob in globs {
                match GlobBuilder::new(glob.as_ref())
                    .literal_separator(true)
                    .build()
                {
                    Ok(compiled) => {
                        let _builder = builder.add(compiled);
                    }
                    Err(error) => {
                        build_result = Err(PathGlobsError::BadGlob {
                            glob: GlobSchema::from(glob.as_ref().to_owned()),
                            reason: GlobRefusal::from(error.to_string()),
                        });
                        break;
                    }
                }
            }
            build_result.and_then(|()| {
                builder
                    .build()
                    .map(|set| CompiledPathGlobs::Patterns {
                        set,
                        prefixes: extract_prefixes(globs).unwrap_or_default(),
                    })
                    .map_err(|error| PathGlobsError::BadGlob {
                        glob: GlobSchema::default(),
                        reason: GlobRefusal::from(error.to_string()),
                    })
            })
        };

        let outcome = match &result {
            Ok(_) => PathGlobsOutcome::Ok,
            Err(_) => PathGlobsOutcome::BadGlob,
        };
        self.instruments
            .outcome(PathGlobsPoint::Compile.into(), outcome.into());
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: PathGlobsCount::GlobsIn.into(),
                value: CountAmount::from(globs_count),
            }],
        );
        result
    }

    fn parse(&self, glob: &Glob) -> Result<(), PathGlobsError> {
        let start = self.instruments.enter(PathGlobsPoint::Parse.into());
        let result = GlobBuilder::new(glob.as_ref())
            .literal_separator(true)
            .build()
            .map(|_| ())
            .map_err(|error| PathGlobsError::BadGlob {
                glob: GlobSchema::from(glob.as_ref().to_owned()),
                reason: GlobRefusal::from(error.to_string()),
            });
        let outcome = match &result {
            Ok(()) => PathGlobsOutcome::Ok,
            Err(_) => PathGlobsOutcome::BadGlob,
        };
        self.instruments
            .outcome(PathGlobsPoint::Parse.into(), outcome.into());
        self.instruments.leave(start, &[]);
        result
    }

    fn select(
        &self,
        paths: &[FilePath],
        includes: &[&Self::Compiled],
        exclude: &Self::Compiled,
        out: &mut Vec<ListedNumber>,
    ) {
        let start = self.instruments.enter(PathGlobsPoint::Select.into());
        select_indices(paths, includes, exclude, out);
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: PathGlobsCount::PathsIn.into(),
                    value: CountAmount::from(u64::try_from(paths.len()).unwrap_or(u64::MAX)),
                },
                MeasurementCount {
                    name: PathGlobsCount::SelectedOut.into(),
                    value: CountAmount::from(u64::try_from(out.len()).unwrap_or(u64::MAX)),
                },
            ],
        );
    }
}
