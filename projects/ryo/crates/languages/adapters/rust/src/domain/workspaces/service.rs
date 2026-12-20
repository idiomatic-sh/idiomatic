//! The `workspaces` service: which workspace holds a package, and which packages a workspace holds, with no IO and no ports. What the
//! files hold is what the pass has been told; what it has not been told, it wants (`Looking`).
use super::constants::{HERE, PATTERN, PENDING, SEPARATOR, UP};
use super::errors::WorkspacesError;
use super::interface::WorkspacesServicePort;
use super::types::{
    Exclusion, Globbing, Looking, Reason, SegmentMatch, WorkspaceConfiguration, WorkspaceMembers,
    WorkspaceRoot,
};
use crate::domain::dependencies::interface::ReadDeclarationsServicePort as ReadDeclarations;
use crate::domain::dependencies::types::Shared;
use crate::domain::paths::interface::PathsServicePort as Paths;
use crate::domain::paths::types::{
    DirectoryEntries, Entry, EntryKind, EntryName, KnownAnswer, Lying, Matching, Relative,
    RepoPath, RepoPathList, Section, Settlement,
};
use crate::domain::rust_targets::types::{Manifest, Pattern, WorkspaceSection};
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use std::collections::BTreeSet;

/// Read workspace membership using the provider's paths and manifest resolver.
#[derive(Debug)]
pub(super) struct WorkspacesService<P, D, I> {
    /// Resolve paths relative to workspace directories.
    paths: P,
    /// Resolve declared path dependencies.
    dependencies: D,
    /// Kit shared with the project reader.
    instruments: I,
}

impl<P: Paths, D: ReadDeclarations, I: Instruments> WorkspacesService<P, D, I> {
    /// Bind workspace discovery once for this provider.
    pub(super) const fn new(paths: P, dependencies: D, instruments: I) -> Self {
        Self {
            paths,
            dependencies,
            instruments,
        }
    }

    /// What the directory `directory` holds, as it was told.
    fn entries_of(
        &self,
        looking: &mut Looking,
        directory: &RepoPath,
    ) -> impl Iterator<Item = Entry> + use<P, D, I> {
        let entries = match self.paths.told(&mut looking.directories, directory) {
            KnownAnswer::Known(DirectoryEntries(entries)) => entries,
            KnownAnswer::Unknown => Vec::new(),
        };
        entries.into_iter()
    }

    /// Whether `name` matches `pattern`, as it was told, or why `pattern` is invalid.
    fn matching_of(
        &self,
        looking: &mut Looking,
        pattern: &Pattern,
        name: &EntryName,
    ) -> Result<Matching, Reason> {
        Option::from(self.paths.told(
            &mut looking.matches,
            &SegmentMatch {
                pattern: pattern.clone(),
                name: name.clone(),
            },
        ))
        .unwrap_or(Ok(Matching::Differs))
    }

    /// Whether the text has a pattern's characters.
    fn is_pattern(text: &Pattern) -> Globbing {
        if text.contains(PATTERN) {
            Globbing::Glob
        } else {
            Globbing::Plain
        }
    }

    /// Expands one glob path segment `part` across `parents`, validating `part` even when no directory
    /// entries exist under `parents`.
    fn expand_glob_step(
        &self,
        looking: &mut Looking,
        parents: &[RepoPath],
        part: &Pattern,
    ) -> Result<Vec<RepoPath>, Reason> {
        let mut next = Vec::new();
        let mut validated = false;
        for parent in parents {
            for entry in self.entries_of(looking, parent) {
                if entry.kind != EntryKind::Directory {
                    continue;
                }
                validated = true;
                if self.matching_of(looking, part, &entry.name)? == Matching::Matches {
                    next.extend(Option::from(
                        self.paths.join(parent, &Relative(entry.name.0.clone())),
                    ));
                }
            }
        }
        if !validated {
            let _: Matching = self.matching_of(looking, part, &EntryName::default())?;
        }
        Ok(next)
    }

    /// The directories below `directory` that a pattern of parts cut at `/` names: each part is a pattern that does not cross a `/`.
    fn expand(
        &self,
        looking: &mut Looking,
        directory: &RepoPath,
        pattern: &Pattern,
    ) -> Result<Vec<RepoPath>, Reason> {
        let mut found = vec![directory.clone()];
        for part in pattern
            .split(SEPARATOR)
            .filter(|part| !part.is_empty() && *part != HERE)
        {
            let part = Pattern(part.into());
            found = if Self::is_pattern(&part) == Globbing::Glob && *part.0 != *UP {
                self.expand_glob_step(looking, &found, &part)?
            } else {
                found
                    .iter()
                    .filter_map(|parent| {
                        Option::from(self.paths.join(parent, &Relative(part.0.clone())))
                    })
                    .collect()
            };
        }
        Ok(found)
    }
}

impl<P: Paths, D: ReadDeclarations, I: Instruments> WorkspacesServicePort
    for WorkspacesService<P, D, I>
{
    fn load(&self, looking: &mut Looking, path: &RepoPath) -> Result<Manifest, Reason> {
        Option::from(self.paths.told(&mut looking.manifests, path))
            .unwrap_or_else(|| Err(Reason(PENDING.into())))
    }

    fn configurations_above(
        &self,
        looking: &mut Looking,
        directory: &RepoPath,
    ) -> impl Iterator<Item = WorkspaceConfiguration> + use<P, D, I> {
        let configurations = match self.paths.told(&mut looking.configurations, directory) {
            KnownAnswer::Known(configurations) => configurations,
            KnownAnswer::Unknown => Vec::new(),
        };
        configurations.into_iter()
    }

    fn root_of(&self, looking: &mut Looking, path: &RepoPath) -> WorkspaceRoot {
        // A manifest that cannot be read is refused where the packages are read; here it names no workspace.
        let Ok(manifest) = self.load(looking, path) else {
            return WorkspaceRoot::Absent;
        };
        if matches!(manifest.workspace, Section::Present(_)) {
            return WorkspaceRoot::Found(path.clone());
        }
        if let Section::Present(package) = &manifest.package
            && let Section::Present(named) = &package.workspace
        {
            return WorkspaceRoot::from(
                Option::from(
                    self.paths
                        .join(&self.paths.directory_of(path), &Relative(named.0.clone())),
                )
                .map(|directory| self.paths.manifest_in(&directory)),
            );
        }
        let mut directory = self.paths.directory_of(path);
        while !directory.is_empty() {
            directory = self.paths.directory_of(&directory);
            let candidate = self.paths.manifest_in(&directory);
            if self
                .load(looking, &candidate)
                .is_ok_and(|each| matches!(each.workspace, Section::Present(_)))
            {
                return WorkspaceRoot::Found(candidate);
            }
        }
        WorkspaceRoot::Absent
    }

    fn excluded(
        &self,
        workspace: &WorkspaceSection,
        root: &RepoPath,
        path: &RepoPath,
    ) -> Exclusion {
        let left_out = workspace
            .exclude
            .iter()
            .filter_map(|each| Option::from(self.paths.join(root, &Relative(each.0.clone()))))
            .any(|each| self.paths.within(path, &each) == Lying::Within);
        let named = workspace
            .members
            .iter()
            .filter(|each| Self::is_pattern(each) == Globbing::Plain)
            .filter_map(|each| Option::from(self.paths.join(root, &Relative(each.0.clone()))))
            .any(|each| self.paths.within(path, &each) == Lying::Within);
        if left_out && !named {
            Exclusion::Excluded
        } else {
            Exclusion::Included
        }
    }

    fn members_of(
        &self,
        looking: &mut Looking,
        root: &RepoPath,
    ) -> Result<WorkspaceMembers, WorkspacesError> {
        let table = self
            .load(looking, root)
            .map_err(|reason| WorkspacesError::Unreadable {
                manifest: root.clone(),
                reason,
            })?;
        let Section::Present(workspace) = &table.workspace else {
            return Ok(WorkspaceMembers {
                root: table,
                members: BTreeSet::from([root.clone()]),
            });
        };
        let directory = self.paths.directory_of(root);
        // A virtual manifest, with no package of its own, is no member of its workspace.
        let mut members = match table.package {
            Section::Absent => BTreeSet::new(),
            Section::Present(_) => BTreeSet::from([root.clone()]),
        };
        for pattern in &workspace.members {
            match Self::is_pattern(pattern) {
                Globbing::Glob => {
                    let expanded = self
                        .expand(looking, &directory, pattern)
                        .map_err(|reason| WorkspacesError::Pattern {
                            manifest: root.clone(),
                            pattern: pattern.clone(),
                            reason,
                        })?;
                    for found in expanded {
                        let manifest = self.paths.manifest_in(&found);
                        if self.excluded(workspace, &directory, &found) == Exclusion::Included
                            && self.load(looking, &manifest).is_ok()
                        {
                            members.extend([manifest]);
                        }
                    }
                }
                Globbing::Plain => members.extend(
                    Option::from(self.paths.join(&directory, &Relative(pattern.0.clone())))
                        .map(|found| self.paths.manifest_in(&found)),
                ),
            }
        }
        // Packages the members depend on by path, from inside the workspace's directory, are members too.
        let mut queue: Vec<RepoPath> = members.iter().cloned().collect();
        while let Some(member) = queue.pop() {
            let each = self
                .load(looking, &member)
                .map_err(|reason| WorkspacesError::Member {
                    manifest: member.clone(),
                    reason,
                })?;
            // A package `[patch]` puts in a directory is not made a member by it, as Cargo does not.
            let shared = Shared {
                directory: &directory,
                dependencies: &workspace.dependencies,
                patches: &[],
            };
            for dependency in self.dependencies.declared_of(
                &self.paths.directory_of(&member),
                &each,
                shared,
                &mut looking.platforms,
            ) {
                let Some(target) = dependency.target else {
                    continue;
                };
                let inside = self.paths.directory_of(&target);
                if self.paths.within(&inside, &directory) == Lying::Within
                    && !members.contains(&target)
                    && self.excluded(workspace, &directory, &inside) == Exclusion::Included
                    && self
                        .load(looking, &target)
                        .is_ok_and(|found| matches!(found.package, Section::Present(_)))
                {
                    members.extend([target.clone()]);
                    queue.push(target);
                }
            }
        }
        Ok(WorkspaceMembers {
            root: table,
            members,
        })
    }

    fn settled(&self, looking: &Looking) -> Settlement {
        let all = [
            self.paths.settlement_of(&looking.manifests),
            self.paths.settlement_of(&looking.directories),
            self.paths.settlement_of(&looking.matches),
            self.paths.settlement_of(&looking.configurations),
            self.paths.settlement_of(&looking.platforms),
        ];
        if all.iter().all(|each| *each == Settlement::Settled) {
            Settlement::Settled
        } else {
            Settlement::Wanting
        }
    }
    fn candidates(&self, supplied: &[ManifestFile]) -> RepoPathList {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(WorkspaceInputs.candidates)
            )),
            || {
                RepoPathList(
                    supplied
                        .iter()
                        .map(|manifest| RepoPath(manifest.path.as_ref().into()))
                        .filter(|path| {
                            *self.paths.name_of(path).0
                                == *crate::domain::paths::constants::MANIFEST
                        })
                        .collect(),
                )
            },
        )
    }
}
