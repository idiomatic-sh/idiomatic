//! The `check` service: local free-function helpers, private to this use case.

use std::collections::{BTreeMap, BTreeSet};

use super::errors::CheckError;
use super::types::{InventoryMatch, Listing, RuleFilter};
use crate::domain::planning::service::{
    configured, matches_pattern, narrow, rule_selected as pattern_selected,
};
use crate::domain::planning::types::{RuleMatch, RulePattern};
use crate::domain::reporting::types::Reuse;
use crate::outbound::analysis::types::AnalysisReport;
use crate::outbound::check_store::types::{
    Checked, CheckedFile, CheckedLocation, CheckedPath, SourcedFile,
};
use crate::outbound::repository::interface::Repository;
use tastemaker_values::domain::applications::types::{
    AnswerCell, CellValue, LintAnswer, LintUnknown, Plan,
};
use tastemaker_values::domain::findings::service::printed;
use tastemaker_values::domain::findings::types::{Finding, FindingRule, Fingerprint, Report};
use tastemaker_values::domain::governance::types::Answers;
use tastemaker_values::domain::linting::service::repository_path;
use tastemaker_values::domain::paths::service::containment;
use tastemaker_values::domain::paths::types::{Containment, RepoPath};

/// The manifest failure of `file`, as the use case's error.
pub(super) fn manifest_error(
    file: &RepoPath,
) -> impl Fn(crate::outbound::manifest::errors::ManifestError) -> CheckError + '_ {
    move |source| CheckError::Manifest {
        file: file.0.to_string(),
        source,
    }
}

/// The lint call's rows and unknowns, their paths relative to the repository rather than to the lint call's root.
pub(super) fn lint_answers(plan: &Plan, report: AnalysisReport) -> Answers {
    let answers = report
        .findings
        .into_iter()
        .map(|found| LintAnswer {
            path: repository_path(&plan.base, found.path),
            rule: found.rule,
            cells: found
                .cells
                .into_iter()
                .map(|cell| AnswerCell {
                    value: match cell.value {
                        CellValue::File(path) => CellValue::File(repository_path(&plan.base, path)),
                        other @ (CellValue::Span(_) | CellValue::Text(_)) => other,
                    },
                    name: cell.name,
                })
                .collect(),
        })
        .collect();
    let unknowns = report
        .unknowns
        .into_iter()
        .map(|missing| LintUnknown {
            path: repository_path(&plan.base, missing.path),
            rule: missing.rule,
            message: missing.message,
        })
        .collect();
    let unread = report
        .unread
        .into_iter()
        .map(|path| repository_path(&plan.base, path))
        .collect();
    Answers {
        answers,
        unknowns,
        unread,
    }
}

/// The directory of the package the version `release` is in: one of the workspace's, or the one a package only a
/// scenario's own `tastemaker.toml` names was found in, which its name holds.
pub(super) fn package_of(
    release: &tastemaker_values::domain::packages::types::Release,
    packages: &BTreeMap<
        tastemaker_values::domain::packages::types::PackageName,
        tastemaker_values::domain::packages::types::ResolvedPackage,
    >,
) -> Option<tastemaker_values::domain::packages::types::PackageRoot> {
    packages
        .get(&release.package)
        .map(|package| package.directory.clone())
        .or_else(|| {
            release.package.0.split_once('@').map(|(_, directory)| {
                tastemaker_values::domain::packages::types::PackageRoot(directory.into())
            })
        })
}

/// The files beneath `prefixes`, their symbolic links among them, and the links alone.
pub(super) fn listing(
    repository: &dyn Repository,
    prefixes: &[RepoPath],
) -> Result<Listing, CheckError> {
    let mut files = BTreeSet::new();
    let mut links = BTreeSet::new();
    for prefix in prefixes {
        let walk = repository.walk(prefix)?;
        files.extend(walk.files);
        files.extend(walk.links.iter().cloned());
        links.extend(walk.links);
    }
    Ok(Listing {
        files: files.into_iter().collect(),
        links: links.into_iter().collect(),
    })
}

/// Restrict only the caller's report. Identities include the file path, so omitting
/// other files cannot change the ordinal of any remaining finding.
pub(super) fn scoped(mut report: Report, within: &[RepoPath]) -> Report {
    if !within.is_empty() {
        let selected = |path: &RepoPath| {
            within
                .iter()
                .any(|scope| containment(path, scope) == Containment::Inside)
        };
        report.findings.retain(|finding| selected(&finding.path));
        report
            .suppressed
            .retain(|accepted| selected(&accepted.finding.path));
        report.sourced.clear();
    }
    report
}

/// What a whole check keeps for the next: the files as read, and what was settled of them.
pub(super) fn checked_of(
    judged: &Report,
    current: Vec<CheckedFile>,
    known: tastemaker_values::domain::digests::types::Digest,
) -> Checked {
    Checked {
        sourced: judged
            .sourced
            .iter()
            .map(|(path, incoming)| SourcedFile {
                path: CheckedPath(path.0.clone()),
                incoming: *incoming,
            })
            .collect(),
        files: current,
        findings: judged.findings.clone(),
        suppressed: judged.suppressed.clone(),
        evaluated: judged.evaluated.clone(),
        known,
    }
}

/// Whether two sorted file inventories hold the same locations and content digests.
/// File stamps (size and modification time) are ignored when a content digest was computed,
/// because stamps are only a fast-path to avoid re-reading; for unreadable files whose digest
/// is empty, matching stamps are still required so edits cannot produce a stale cache hit.
pub(super) fn inventory_match(left: &[CheckedFile], right: &[CheckedFile]) -> InventoryMatch {
    if left.len() == right.len()
        && left.iter().zip(right).all(|(left_file, right_file)| {
            left_file.location == right_file.location
                && left_file.digest == right_file.digest
                && (!left_file.digest.0.is_empty() || left_file.stamp == right_file.stamp)
        })
    {
        InventoryMatch::Same
    } else {
        InventoryMatch::Different
    }
}

/// What the last check settled, for the files that are as they were: the same digest, settled against the same rules.
pub(super) fn reusable(
    kept: &Checked,
    current: &[CheckedFile],
    known: &tastemaker_values::domain::digests::types::Digest,
) -> Reuse {
    if kept.known != *known {
        return Reuse::default();
    }
    let as_they_were: BTreeMap<RepoPath, Fingerprint> = kept
        .sourced
        .iter()
        .filter(|was| {
            // Both inventories are stored in location order (`Repository` before `Package`, then path).
            // Looking up each target by a linear scan makes reuse quadratic once every template has a fingerprint.
            let digested = |files: &[CheckedFile]| {
                files
                    .binary_search_by(|file| match &file.location {
                        CheckedLocation::Repository(path) => path.cmp(&was.path),
                        CheckedLocation::Package { .. } => std::cmp::Ordering::Greater,
                    })
                    .map_or(None, |index| {
                        files.get(index).map(|file| file.digest.clone())
                    })
            };
            digested(current).is_some_and(|digest| {
                !digest.0.is_empty() && digested(&kept.files).as_ref() == Some(&digest)
            })
        })
        .map(|was| (RepoPath(was.path.0.clone()), was.incoming))
        .collect();
    Reuse {
        findings: kept
            .findings
            .iter()
            .filter(|finding| as_they_were.contains_key(&finding.path))
            .cloned()
            .collect(),
        suppressed: kept
            .suppressed
            .iter()
            .filter(|accepted| as_they_were.contains_key(&accepted.finding.path))
            .cloned()
            .collect(),
        incoming: as_they_were,
    }
}

/// Borrows `filters` as planning patterns.
fn patterns(filters: &[RuleFilter]) -> Vec<RulePattern<'_>> {
    filters
        .iter()
        .map(|filter| RulePattern(&filter.0))
        .collect()
}

/// Whether `rule`'s printed id matches any filter in `filters` (or all when `filters` is empty).
pub(super) fn rule_selected(rule: &FindingRule, filters: &[RuleFilter]) -> RuleMatch {
    pattern_selected(rule, &patterns(filters))
}

/// Ensures every `--rule` pattern matches at least one configured rule or check in `plan`.
pub(super) fn validate_rules(
    plan: &Plan,
    findings: &[Finding],
    filters: &[RuleFilter],
) -> Result<(), CheckError> {
    let all = configured(plan, findings);
    for filter in filters {
        let matched = all.iter().any(|rule| {
            matches_pattern(&printed(rule), RulePattern(&filter.0)) == RuleMatch::Selected
        });
        if !matched {
            return Err(CheckError::UnknownRule {
                rule: filter.0.to_string(),
            });
        }
    }
    Ok(())
}

/// Whether every `--rule` filter already matches a rule or check recorded in a warm `report`.
pub(super) fn filters_known_in_report(report: &Report, filters: &[RuleFilter]) -> RuleMatch {
    let all_matched = filters.iter().all(|filter| {
        report
            .evaluated
            .iter()
            .chain(report.findings.iter().map(|finding| &finding.rule))
            .chain(
                report
                    .suppressed
                    .iter()
                    .map(|accepted| &accepted.finding.rule),
            )
            .any(|rule| {
                matches_pattern(&printed(rule), RulePattern(&filter.0)) == RuleMatch::Selected
            })
    });
    if all_matched {
        RuleMatch::Selected
    } else {
        RuleMatch::Skipped
    }
}

/// Narrows `plan` before running ryo so only matched rules and built-in checks execute.
pub(super) fn prune_plan(plan: &mut Plan, filters: &[RuleFilter]) {
    narrow(plan, &patterns(filters));
}

/// Restricts a report to the findings, suppressions, and evaluated rules matching `filters`.
pub(super) fn filtered_rules(mut report: Report, filters: &[RuleFilter]) -> Report {
    if !filters.is_empty() {
        let selected = patterns(filters);
        report
            .findings
            .retain(|finding| pattern_selected(&finding.rule, &selected) == RuleMatch::Selected);
        report.suppressed.retain(|accepted| {
            pattern_selected(&accepted.finding.rule, &selected) == RuleMatch::Selected
        });
        report
            .evaluated
            .retain(|rule| pattern_selected(rule, &selected) == RuleMatch::Selected);
        report.sourced.clear();
    }
    report
}
