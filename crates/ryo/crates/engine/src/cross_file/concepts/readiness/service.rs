//! Request readiness: withheld checks, syntax-rejection skipping, absent-file partials, and
//! [`IncompleteRead`] assembly for `restrict_uncertain`.

use super::schema::{filesystem_file_name, request_file_id, request_file_path};
use super::types::ReadinessVerdict;
use crate::cross_file::concepts::joined::types::{
    FrontierSlotKey, JoinedHandovers, OwnedCutFrontier,
};
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::constants::{MSG_ABSENT_FILE, MSG_WITHHELD_SKIPPED};
use crate::cross_file::types::{CrossFilePartial, PartialPlace, RequestFile};
use crate::scan::concepts::completeness::types::{IncompleteRead, IncompleteScope};
use crate::scan::concepts::outcomes::types::{BindingPlace, PartialRead};
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::RequestPlace;
use ryo_language::FilePath;
use ryo_operators::RuleOrdinal;
use ryo_programs::{Programs, RuleCoverage};
use ryo_relations::{Catalog, Missing, RelationName};
use ryo_table::Tables;

/// Whether a rule's plan is cut across per-file and cross-file phases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CutPresence {
    /// Whole rule executes in the cross-file phase without per-file frontiers.
    Uncut,
    /// Rule has a split cut consuming per-file frontiers.
    Split,
}

/// Named incomplete relation paired with the scope where rows may be missing.
struct IncompleteNamed {
    /// Relation name matched against program base inputs.
    name: RelationName,
    /// File or repository scope of the partial evidence.
    scope: IncompleteScope,
}

/// Whether every listed file in a cut rule was syntax-rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AllSkipped {
    /// At least one listed file was not syntax-rejected.
    No,
    /// Every listed file was syntax-rejected; the rule is withheld.
    Yes,
}

/// Syntax-rejected paths collected from cut frontiers together with the all-skipped verdict.
struct FrontierReadiness {
    /// Sorted, deduplicated paths skipped for syntax errors.
    skipped: Vec<FilePath>,
    /// Whether every listed file was skipped.
    all_skipped: AllSkipped,
}

/// Appends project-scope partials read by `coverage` into `partial` and `incomplete_names`.
fn collect_project_partials<S, Cat>(
    catalog: &Cat,
    coverage: &RuleCoverage,
    population: Option<&CollectedPopulation<S::Packed>>,
    joined: &JoinedHandovers<S>,
    partial: &mut Vec<CrossFilePartial>,
    incomplete_names: &mut Vec<IncompleteNamed>,
) where
    S: Tables,
    Cat: Catalog,
{
    let Some(pop) = population else {
        return;
    };
    for item in &pop.partials {
        let rel_name: &str = catalog.name(item.relation).into();
        if !coverage.reads.iter().any(|read| read.as_ref() == rel_name) {
            continue;
        }
        partial.push(CrossFilePartial {
            at: item.at.clone(),
            read: PartialRead::catalog(item.relation, item.cause.clone(), item.lacking),
        });
        let scope = match &item.at {
            PartialPlace::Repository => IncompleteScope::Repository,
            PartialPlace::File(path) => joined
                .path_ids
                .get(path)
                .map_or(IncompleteScope::Repository, |&id| IncompleteScope::File(id)),
        };
        incomplete_names.push(IncompleteNamed {
            name: RelationName::from(rel_name.to_owned()),
            scope,
        });
    }
}

/// Records per-file cut frontier partials and syntax-rejected files for a cut rule.
fn collect_frontier_readiness<S, Cat>(
    catalog: &Cat,
    binding: BindingPlace,
    request: RequestPlace,
    files: &[RequestFile<'_>],
    joined: &JoinedHandovers<S>,
    partial: &mut Vec<CrossFilePartial>,
    incomplete_names: &mut Vec<IncompleteNamed>,
) -> Result<FrontierReadiness, FileRefusal>
where
    S: Tables,
    Cat: Catalog,
{
    let mut skipped: Vec<FilePath> = Vec::new();
    for req_file in files {
        let file_id = request_file_id(req_file);
        let path = FilePath::from(request_file_path(req_file).as_ref().to_owned());
        let key = FrontierSlotKey {
            file: file_id,
            binding,
            request,
        };
        let Some(frontier) = joined.frontiers.get(&key) else {
            continue;
        };
        match frontier {
            OwnedCutFrontier::Rows {
                partial: file_parts,
                ..
            }
            | OwnedCutFrontier::Empty {
                partial: file_parts,
            } => {
                let scope = joined
                    .path_ids
                    .get(&path)
                    .map_or(IncompleteScope::File(file_id), |&id| {
                        IncompleteScope::File(id)
                    });
                for part in file_parts {
                    partial.push(CrossFilePartial {
                        at: PartialPlace::File(path.clone()),
                        read: part.clone(),
                    });
                    let rel_name = if let Some(rel) = part.catalog_relation() {
                        RelationName::from(<&str>::from(catalog.name(rel)).to_owned())
                    } else if let Some(name) = part.named_relation() {
                        name.clone()
                    } else {
                        continue;
                    };
                    incomplete_names.push(IncompleteNamed {
                        name: rel_name,
                        scope,
                    });
                }
            }
            OwnedCutFrontier::SyntaxRejected => skipped.push(path),
            OwnedCutFrontier::Refused(refusal) => return Err(refusal.clone()),
        }
    }
    skipped.sort_unstable();
    skipped.dedup();
    let all_skipped = if !files.is_empty()
        && files.iter().all(|req_file| {
            skipped
                .binary_search_by(|skip_path| {
                    skip_path.as_ref().cmp(request_file_path(req_file).as_ref())
                })
                .is_ok()
        }) {
        for path in &skipped {
            partial.push(CrossFilePartial {
                at: PartialPlace::File(path.clone()),
                read: PartialRead::named(
                    RelationName::from(<&str>::from(filesystem_file_name()).to_owned()),
                    PartialCause::from(MSG_WITHHELD_SKIPPED.to_owned()),
                    Missing::Any,
                ),
            });
        }
        AllSkipped::Yes
    } else {
        AllSkipped::No
    };
    Ok(FrontierReadiness {
        skipped,
        all_skipped,
    })
}

/// Inspects project partials, per-file frontiers, syntax rejections, and absent files to determine
/// whether a rule is withheld or ready to evaluate with its [`IncompleteRead`] set.
///
/// # Errors
///
/// Propagates any per-file [`FileRefusal`] carried in a cut frontier.
#[expect(
    clippy::too_many_arguments,
    reason = "Readiness evaluation aggregates coverage, catalog, programs, rule, binding, request, files, inventory, cut flag, population, and handovers."
)]
pub(crate) fn prepare_request_readiness<S, Cat>(
    catalog: &Cat,
    programs: &Programs,
    rule: RuleOrdinal,
    coverage: &RuleCoverage,
    binding: BindingPlace,
    request: RequestPlace,
    files: &[RequestFile<'_>],
    inventory: &[FilePath],
    cut_presence: CutPresence,
    population: Option<&CollectedPopulation<S::Packed>>,
    joined: &JoinedHandovers<S>,
) -> Result<ReadinessVerdict, FileRefusal>
where
    S: Tables,
    Cat: Catalog,
{
    let mut partial = Vec::new();
    let mut incomplete_names: Vec<IncompleteNamed> = Vec::new();
    collect_project_partials(
        catalog,
        coverage,
        population,
        joined,
        &mut partial,
        &mut incomplete_names,
    );

    if files.is_empty() && !inventory.is_empty() && cut_presence == CutPresence::Split {
        let mut withheld_partials = Vec::with_capacity(inventory.len() + partial.len());
        for inv_path in inventory {
            withheld_partials.push(CrossFilePartial {
                at: PartialPlace::File(inv_path.clone()),
                read: PartialRead::named(
                    RelationName::from(<&str>::from(filesystem_file_name()).to_owned()),
                    PartialCause::from(MSG_WITHHELD_SKIPPED.to_owned()),
                    Missing::Any,
                ),
            });
        }
        withheld_partials.extend(partial);
        return Ok(ReadinessVerdict::Withheld {
            partial: withheld_partials,
            skipped: Vec::new(),
        });
    }

    let skipped = if cut_presence == CutPresence::Split {
        let frontier_state = collect_frontier_readiness(
            catalog,
            binding,
            request,
            files,
            joined,
            &mut partial,
            &mut incomplete_names,
        )?;
        if frontier_state.all_skipped == AllSkipped::Yes {
            return Ok(ReadinessVerdict::Withheld {
                partial,
                skipped: frontier_state.skipped,
            });
        }
        frontier_state.skipped
    } else {
        Vec::new()
    };

    let fs_name: &str = filesystem_file_name().into();
    let reads_fs_file = coverage.reads.iter().any(|read| read.as_ref() == fs_name);
    if cut_presence == CutPresence::Uncut && reads_fs_file {
        for req_file in files {
            if let RequestFile::Absent { path, .. } = req_file {
                let already_reported = partial.iter().any(|entry| match &entry.at {
                    PartialPlace::File(existing) => existing.as_ref() == path.as_ref(),
                    PartialPlace::Repository => false,
                });
                if !already_reported {
                    partial.push(CrossFilePartial {
                        at: PartialPlace::File(FilePath::from(path.as_ref().to_owned())),
                        read: PartialRead::named(
                            RelationName::from(<&str>::from(filesystem_file_name()).to_owned()),
                            PartialCause::from(MSG_ABSENT_FILE.to_owned()),
                            Missing::Any,
                        ),
                    });
                }
            }
        }
    }

    let bases = ryo_programs::load::service::bases(programs, rule);
    let mut incomplete = Vec::new();
    for item in incomplete_names {
        for base in bases {
            if base.name == item.name {
                incomplete.push(IncompleteRead {
                    input: base.node,
                    scope: item.scope,
                });
            }
        }
    }

    Ok(ReadinessVerdict::Ready {
        partial,
        skipped,
        incomplete,
    })
}
