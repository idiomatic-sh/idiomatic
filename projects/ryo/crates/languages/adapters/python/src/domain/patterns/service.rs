//! The `patterns` service: free functions named by verb over the packages' patterns and directories, with no IO and no ports. A pattern
//! is a glob of path parts: `*` and `?` inside one part, `**` for any number of parts.

use super::interface::{Patterns, WorkspaceEntry};

use crate::domain::patterns::constants::{ANY_ONE, ANY_PARTS, ANY_RUN, HERE, SEPARATOR};
use crate::domain::patterns::types::{Directory, Matching, Pattern, PatternPart};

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
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PatternsService;

impl Patterns for PatternsService {
    type Matcher<'i, I: ryo_language::Instruments + 'i> = super::types::WorkspaceMatcher<'i, I>;
    fn matcher<'i, I>(&self, instruments: &'i I) -> Self::Matcher<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::WorkspaceMatcher { instruments }
    }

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
impl<I: ryo_language::Instruments> super::interface::MatchWorkspaces
    for super::types::WorkspaceMatcher<'_, I>
{
    fn members_of<P>(&self, packages: &[P]) -> Vec<P::Membership>
    where
        P: WorkspaceEntry,
    {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WorkspaceMatcher.members_of)
            )));
        let mut found = Vec::new();
        for workspace in packages {
            if workspace.members().is_empty() {
                continue;
            }
            let base = workspace.directory();
            for member in packages {
                if member.manifest() == workspace.manifest() {
                    continue;
                }
                let Some(inside) = within(base, member.directory()) else {
                    continue;
                };
                let named_by = |patterns: &[Pattern]| {
                    patterns.iter().any(|pattern| {
                        PatternsService.matches_directory(pattern, inside) == Matching::Matches
                    })
                };
                if named_by(workspace.members()) && !named_by(workspace.excludes()) {
                    found.push(workspace.membership(member));
                }
            }
        }
        self.instruments.leave(mark, &[]);
        found
    }
}
