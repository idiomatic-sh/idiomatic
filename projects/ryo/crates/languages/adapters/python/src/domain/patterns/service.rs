//! Match workspace globs against relative directories. Within one path component, `*` matches
//! any run of characters and `?` matches one character. A `**` component matches zero or more components.
use super::interface::PatternsServicePort;
use super::types::{PackageMembership, PackageMemberships, WorkspaceEntry};
use crate::domain::patterns::constants::{ANY_ONE, ANY_PARTS, ANY_RUN, HERE, SEPARATOR};
use crate::domain::patterns::types::{Directory, Matching, Pattern, PatternPart};
use ryo_language::Instruments;
use ryo_language::PointName;

/// Whether the parts of a pattern name the parts of a directory one by one.
fn parts_match(wanted: &[PatternPart<'_>], found: &[PatternPart<'_>]) -> Matching {
    let Some((first, rest)) = wanted.split_first() else {
        return if found.is_empty() {
            Matching::Matches
        } else {
            Matching::Differs
        };
    };
    if first.0 == ANY_PARTS {
        return if (0..=found.len())
            .filter_map(|skip| found.get(skip..))
            .any(|tail| parts_match(rest, tail) == Matching::Matches)
        {
            Matching::Matches
        } else {
            Matching::Differs
        };
    }
    match found.split_first() {
        Some((head, others))
            if text_matches(*first, *head) == Matching::Matches
                && parts_match(rest, others) == Matching::Matches =>
        {
            Matching::Matches
        }
        Some(_) | None => Matching::Differs,
    }
}

/// Whether `text` is what the pattern `pattern` of one part names.
fn text_matches(pattern: PatternPart<'_>, text: PatternPart<'_>) -> Matching {
    let mut rest = pattern.0.chars();
    let verdict = match rest.next() {
        None => text.0.is_empty(),
        Some(ANY_RUN) => {
            let after = rest.as_str();
            (0..=text.0.len())
                .filter_map(|place| text.0.get(place..))
                .any(|tail| {
                    text_matches(PatternPart(after), PatternPart(tail)) == Matching::Matches
                })
        }
        Some(ANY_ONE) => {
            let mut others = text.0.chars();
            others.next().is_some()
                && text_matches(PatternPart(rest.as_str()), PatternPart(others.as_str()))
                    == Matching::Matches
        }
        Some(literal) => text.0.strip_prefix(literal).is_some_and(|others| {
            text_matches(PatternPart(rest.as_str()), PatternPart(others)) == Matching::Matches
        }),
    };
    if verdict {
        Matching::Matches
    } else {
        Matching::Differs
    }
}

/// The `patterns` concept's implementation.
#[derive(Clone, Debug)]
pub(super) struct PatternsService<I> {
    /// Kit selected by the provider.
    instruments: I,
}

impl<I: Instruments> PatternsService<I> {
    /// Bind the inputs selected at project construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> PatternsServicePort for PatternsService<I> {
    fn matches_directory(&self, pattern: &Pattern, directory: Directory<'_>) -> Matching {
        let wanted: Vec<PatternPart<'_>> = pattern
            .0
            .split(SEPARATOR)
            .filter(|part| !part.is_empty() && *part != HERE)
            .map(PatternPart)
            .collect();
        let found: Vec<PatternPart<'_>> = directory
            .0
            .split(SEPARATOR)
            .filter(|part| !part.is_empty())
            .map(PatternPart)
            .collect();
        parts_match(&wanted, &found)
    }

    fn members_of<'a, M>(
        &self,
        packages: impl Iterator<Item = WorkspaceEntry<'a, M>> + Clone,
    ) -> PackageMemberships<M>
    where
        M: Eq + Clone + 'a,
    {
        // Preserve the original reader point used by manifest replays.
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(WorkspaceMatcher.members_of)
        )));
        let mut found = Vec::new();
        for workspace in packages.clone() {
            if workspace.members.is_empty() {
                continue;
            }
            let base = workspace.directory;
            for member in packages.clone() {
                if member.manifest == workspace.manifest {
                    continue;
                }
                let Some(inside) = within(base, member.directory) else {
                    continue;
                };
                let named_by = |patterns: &[Pattern]| {
                    patterns
                        .iter()
                        .any(|pattern| self.matches_directory(pattern, inside) == Matching::Matches)
                };
                if named_by(workspace.members) && !named_by(workspace.excludes) {
                    found.push(PackageMembership {
                        workspace: workspace.manifest.clone(),
                        package: member.manifest.clone(),
                    });
                }
            }
        }
        self.instruments.leave(mark, &[]);
        PackageMemberships(found)
    }
}

/// The path `directory` has from `base`, when it is inside it.
fn within<'a>(base: Directory<'_>, directory: Directory<'a>) -> Option<Directory<'a>> {
    if base.0.is_empty() {
        return Some(directory);
    }
    directory
        .0
        .strip_prefix(base.0)
        .and_then(|rest| rest.strip_prefix(SEPARATOR))
        .map(Directory)
}
