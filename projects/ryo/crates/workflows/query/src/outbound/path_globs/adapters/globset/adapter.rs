//! Fast literal binary-search, prefix range, and `globset::GlobSet` implementation of
//! [`PathGlobsOutboundPort`].

use super::constants::{
    GLOB_META_CHARS, PATH_SEPARATOR, PREFIX_DISALLOWED_CHARS, PREFIX_STOP_CHARS,
};
use super::types::{
    CompiledPathGlobs, EmptyMatchPolicy, LiteralPath, MatchOutcome, PathCount, PathIndexRange,
    PathPrefix, PrefixCount, SearchCost,
};
use crate::outbound::path_globs::errors::PathGlobsError;
use crate::outbound::path_globs::interface::PathGlobsOutboundPort;
use crate::outbound::path_globs::types::SelectedGlobPaths;
use crate::outbound::path_globs::types::{
    Glob, GlobPathOrdinal, GlobRefusal, GlobSchema, PathGlobsCount, PathGlobsOutcome,
    PathGlobsPoint, SortedPaths,
};
use globset::{GlobBuilder, GlobSetBuilder};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use ryo_language::author::types::FilePath;

/// `PathGlobsOutboundPort` adapter combining literal binary search, prefix narrowing, and `globset`.
#[derive(Debug)]
pub(super) struct PathGlobsGlobsetAdapter<I> {
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> PathGlobsGlobsetAdapter<I> {
    /// Builds a `globset` path-globs adapter with measuring `instruments`.
    #[must_use = "use the constructed globset adapter as a PathGlobsOutboundPort"]
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// Estimates the path-comparison cost of running two binary searches per prefix range.
fn range_search_cost(range_count: PrefixCount, path_count: PathCount) -> SearchCost {
    let depth = usize::try_from(path_count.0.max(1_usize).ilog2())
        .unwrap_or(0_usize)
        .saturating_add(1_usize);
    SearchCost(range_count.0.saturating_mul(2_usize.saturating_mul(depth)))
}

/// Extracts sorted, non-overlapping fixed prefixes when every pattern permits safe prefix bounds.
fn extract_prefixes(globs: &[Glob]) -> Vec<PathPrefix> {
    if !cfg!(unix) || globs.is_empty() {
        return Vec::new();
    }
    let mut prefixes = Vec::<PathPrefix>::with_capacity(globs.len());
    for glob in globs {
        let pattern = glob.as_ref();
        if pattern.contains(PREFIX_DISALLOWED_CHARS) {
            return Vec::new();
        }
        let Some(first) = pattern.split(PREFIX_STOP_CHARS).next() else {
            return Vec::new();
        };
        let prefix = first.trim_end_matches(PATH_SEPARATOR);
        if prefix.is_empty() {
            return Vec::new();
        }
        prefixes.push(PathPrefix(Box::<str>::from(prefix)));
    }
    prefixes.sort_unstable();
    let mut distinct: Vec<PathPrefix> = Vec::with_capacity(prefixes.len());
    for prefix in prefixes {
        if !distinct
            .last()
            .is_some_and(|prior| prefix.0.starts_with(prior.0.as_ref()))
        {
            distinct.push(prefix);
        }
    }
    distinct
}

/// Returns whether `filter` matches `path` under `empty_policy`.
fn filter_matches(
    filter: &CompiledPathGlobs,
    path: &FilePath,
    empty_policy: EmptyMatchPolicy,
) -> MatchOutcome {
    let match_empty = matches!(empty_policy, EmptyMatchPolicy::MatchAll);
    let raw = path.as_ref();
    let matched = match filter {
        CompiledPathGlobs::Literals(literals) if literals.is_empty() => match_empty,
        CompiledPathGlobs::Literals(literals) => literals
            .binary_search_by(|item| item.0.as_ref().cmp(raw))
            .is_ok(),
        CompiledPathGlobs::Patterns { set, .. } => {
            (match_empty && set.is_empty()) || set.is_match(raw)
        }
    };
    if matched {
        MatchOutcome::Matched
    } else {
        MatchOutcome::Rejected
    }
}

/// Returns non-empty sorted literal candidates when `filter` is a literal-only set.
fn literal_candidates(filter: &CompiledPathGlobs) -> Option<&[LiteralPath]> {
    match filter {
        CompiledPathGlobs::Literals(literals) if !literals.is_empty() => Some(literals.as_slice()),
        CompiledPathGlobs::Literals(_) | CompiledPathGlobs::Patterns { .. } => None,
    }
}

/// Computes sorted candidate index ranges in `paths` when `filter` has cheaper prefix bounds.
fn prefix_ranges(filter: &CompiledPathGlobs, paths: &[FilePath]) -> Option<Vec<PathIndexRange>> {
    let CompiledPathGlobs::Patterns { prefixes, .. } = filter else {
        return None;
    };
    let cost = range_search_cost(PrefixCount(prefixes.len()), PathCount(paths.len()));
    if prefixes.is_empty() || cost.0 >= paths.len() {
        return None;
    }
    let ranges: Vec<PathIndexRange> = prefixes
        .iter()
        .map(|prefix| {
            let start = paths.partition_point(|path| path.as_ref() < prefix.0.as_ref());
            let tail_len = paths.get(start..).map_or(0_usize, |tail| {
                tail.partition_point(|path| path.as_ref().starts_with(prefix.0.as_ref()))
            });
            PathIndexRange {
                start: PathCount(start),
                end: PathCount(start.saturating_add(tail_len)),
            }
        })
        .collect();
    Some(ranges)
}

/// Tests whether `path` satisfies every compiled include filter and avoids `exclude`.
fn path_admitted(
    path: &FilePath,
    includes: &[&CompiledPathGlobs],
    exclude: &CompiledPathGlobs,
) -> MatchOutcome {
    let matched_all = includes.iter().all(|include| {
        filter_matches(include, path, EmptyMatchPolicy::MatchAll) == MatchOutcome::Matched
    });
    let excluded =
        filter_matches(exclude, path, EmptyMatchPolicy::MatchNone) == MatchOutcome::Matched;
    if matched_all && !excluded {
        MatchOutcome::Matched
    } else {
        MatchOutcome::Rejected
    }
}

/// Appends matching ordinals from deduplicated sorted `ranges` into `out`.
fn collect_from_ranges(
    paths: &[FilePath],
    ranges: &[PathIndexRange],
    includes: &[&CompiledPathGlobs],
    exclude: &CompiledPathGlobs,
    out: &mut Vec<GlobPathOrdinal>,
) {
    let mut last_end = 0_usize;
    for range in ranges {
        let start = range.start.0.max(last_end);
        let end = range.end.0;
        if start >= end {
            continue;
        }
        last_end = end;
        let Some(slice) = paths.get(start..end) else {
            continue;
        };
        for (offset, candidate) in slice.iter().enumerate() {
            if path_admitted(candidate, includes, exclude) == MatchOutcome::Matched
                && let Ok(ordinal) = u32::try_from(start.saturating_add(offset))
            {
                out.push(GlobPathOrdinal::from(ordinal));
            }
        }
    }
}

/// Selects matching path ordinals into `out` using literal probes, prefix ranges, or linear scan.
fn select_indices(
    paths: &[FilePath],
    includes: &[&CompiledPathGlobs],
    exclude: &CompiledPathGlobs,
    out: &mut Vec<GlobPathOrdinal>,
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
            let needle = FilePath::from(literal.0.as_ref().to_owned());
            if path_admitted(&needle, includes, exclude) != MatchOutcome::Matched {
                continue;
            }
            let start = paths.partition_point(|candidate| candidate.as_ref() < needle.as_ref());
            if let Some(tail) = paths.get(start..) {
                for (offset, candidate) in tail.iter().enumerate() {
                    if candidate.as_ref() != needle.as_ref() {
                        break;
                    }
                    let index = start.saturating_add(offset);
                    if let Ok(ordinal) = u32::try_from(index) {
                        out.push(GlobPathOrdinal::from(ordinal));
                    }
                }
            }
        }
        return;
    }

    let best_ranges = includes
        .iter()
        .filter_map(|include| prefix_ranges(include, paths))
        .min_by_key(|ranges| {
            ranges
                .iter()
                .map(|range| range.end.0.saturating_sub(range.start.0))
                .sum::<usize>()
        });

    if let Some(ranges) = best_ranges {
        let total_candidates: usize = ranges
            .iter()
            .map(|range| range.end.0.saturating_sub(range.start.0))
            .sum();
        let search = range_search_cost(PrefixCount(ranges.len()), PathCount(paths.len()));
        if total_candidates.saturating_add(search.0) < paths.len() {
            collect_from_ranges(paths, &ranges, includes, exclude, out);
            return;
        }
    }

    for (index, candidate) in paths.iter().enumerate() {
        if path_admitted(candidate, includes, exclude) == MatchOutcome::Matched
            && let Ok(ordinal) = u32::try_from(index)
        {
            out.push(GlobPathOrdinal::from(ordinal));
        }
    }
}

impl<I: Instruments> PathGlobsOutboundPort for PathGlobsGlobsetAdapter<I> {
    type Compiled = CompiledPathGlobs;

    fn compile(&self, globs: &[Glob]) -> Result<Self::Compiled, PathGlobsError> {
        let start = self.instruments.enter(PathGlobsPoint::Compile.into());
        let globs_count = u64::try_from(globs.len()).unwrap_or(u64::MAX);
        let result = if cfg!(unix)
            && globs.iter().all(|glob| {
                let text = glob.as_ref();
                !text.is_empty() && !text.contains(GLOB_META_CHARS)
            }) {
            let mut literals: Vec<LiteralPath> = globs
                .iter()
                .map(|glob| LiteralPath(Box::<str>::from(glob.as_ref())))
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
            match build_result {
                Ok(()) => match builder.build() {
                    Ok(set) => {
                        let prefixes = extract_prefixes(globs);
                        Ok(CompiledPathGlobs::Patterns { set, prefixes })
                    }
                    Err(error) => Err(PathGlobsError::BadGlob {
                        glob: GlobSchema::default(),
                        reason: GlobRefusal::from(error.to_string()),
                    }),
                },
                Err(error) => Err(error),
            }
        };

        let outcome = if result.is_ok() {
            PathGlobsOutcome::Ok
        } else {
            PathGlobsOutcome::BadGlob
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
        let outcome = if result.is_ok() {
            PathGlobsOutcome::Ok
        } else {
            PathGlobsOutcome::BadGlob
        };
        self.instruments
            .outcome(PathGlobsPoint::Parse.into(), outcome.into());
        self.instruments.leave(start, &[]);
        result
    }

    fn select(
        &self,
        paths: &SortedPaths,
        includes: &[&Self::Compiled],
        exclude: &Self::Compiled,
        out: &mut SelectedGlobPaths,
    ) {
        let slice = paths.as_ref();
        let start = self.instruments.enter(PathGlobsPoint::Select.into());
        let paths_in = u64::try_from(slice.len()).unwrap_or(u64::MAX);
        select_indices(slice, includes, exclude, &mut out.0);
        let selected_out = u64::try_from(out.len()).unwrap_or(u64::MAX);
        self.instruments
            .outcome(PathGlobsPoint::Select.into(), PathGlobsOutcome::Ok.into());
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: PathGlobsCount::PathsIn.into(),
                    value: CountAmount::from(paths_in),
                },
                MeasurementCount {
                    name: PathGlobsCount::SelectedOut.into(),
                    value: CountAmount::from(selected_out),
                },
            ],
        );
    }
}
