//! Resolve package ownership and read Python requirements.
//! PEP 503 normalization lowercases names and collapses each run of `-`, `_` and `.` to one `-`.
//! In a PEP 508 requirement such as `name[extras] (>=1) ; marker`, keep the original name and marker alongside the normalized name.

use super::constants::{
    CAUSE_SEPARATOR, DIRECT, FILE_SCHEME, GIT_SCHEME, JOINER, MARKER, NO_MARKER, PARTS, ROOT, UP,
};
use super::constants::{EXTRAS, EXTRAS_END, PARENTHESES};
use super::interface::PackagesServicePort;
use super::types::{
    Cause, FilePlacement, ManifestPath, Marker, Normalized, PackageLocation, PackageName,
    PackageSet, Parsed, Reference, Specifier, Wired, WorkspaceMembership, Written,
};
use crate::domain::patterns::constants::{HERE, SEPARATOR};
use crate::domain::patterns::interface::PatternsServicePort;

use crate::domain::patterns::types::PackageMembership;
use crate::domain::patterns::types::{Directory, PatternPart, WorkspaceEntry};

/// The directory above `directory`; the root above the root.
fn above(directory: Directory<'_>) -> Directory<'_> {
    Directory(
        directory
            .0
            .rsplit_once(SEPARATOR)
            .map_or(ROOT, |(above, _)| above),
    )
}

/// The `packages` concept's implementation.
#[derive(Clone, Debug)]
pub(super) struct PackagesService<P, I> {
    /// Selected patterns implementation.
    patterns: P,
    /// Kit selected by the provider.
    instruments: I,
}

impl<P: PatternsServicePort, I: ryo_language::Instruments> PackagesService<P, I> {
    /// Bind the inputs selected at project construction.
    pub(super) const fn new(patterns: P, instruments: I) -> Self {
        Self {
            patterns,
            instruments,
        }
    }
}

impl<P: PatternsServicePort, I: ryo_language::Instruments> PackagesServicePort
    for PackagesService<P, I>
{
    fn normalized(&self, name: &PackageName) -> Normalized {
        let mut text = String::with_capacity(name.0.len());
        let mut joined = false;
        for each in name.0.chars() {
            if PARTS.contains(&each) {
                if !joined && !text.is_empty() {
                    text.push(JOINER);
                }
                joined = true;
            } else {
                text.extend(each.to_lowercase());
                joined = false;
            }
        }
        if text.ends_with(JOINER) {
            let _: Option<char> = text.pop();
        }
        Normalized(text.into())
    }

    fn url_origin(&self, url: PatternPart<'_>) -> ryo_language::DependencyOrigin {
        let url = url.0.trim();
        if url.starts_with(GIT_SCHEME) {
            ryo_language::DependencyOrigin::Git
        } else if url.starts_with(FILE_SCHEME) {
            ryo_language::DependencyOrigin::Path
        } else {
            ryo_language::DependencyOrigin::Url
        }
    }

    fn origin_of(&self, requirement: &Written) -> ryo_language::DependencyOrigin {
        requirement
            .0
            .split(MARKER)
            .next()
            .and_then(|head| head.split_once(DIRECT))
            .map_or(ryo_language::DependencyOrigin::Registry, |(_, url)| {
                self.url_origin(PatternPart(url))
            })
    }

    fn parsed(&self, requirement: &Written) -> Parsed {
        let (head, marker) = requirement
            .0
            .split_once(MARKER)
            .map_or((&*requirement.0, NO_MARKER), |(head, marker)| {
                (head, marker.trim())
            });
        let head = head.trim_start();
        let end = head
            .find(|each| !(char::is_ascii_alphanumeric(&each) || PARTS.contains(&each)))
            .unwrap_or(head.len());
        let written = PackageName(head.get(..end).unwrap_or(head).into());
        Parsed {
            name: self.normalized(&written),
            written,
            marker: Marker(marker.into()),
        }
    }

    fn specifier_of(&self, requirement: &Written) -> Specifier {
        let head = requirement
            .0
            .split_once(MARKER)
            .map_or(&*requirement.0, |(head, _)| head)
            .trim_start();
        let end = head
            .find(|each| !(char::is_ascii_alphanumeric(&each) || PARTS.contains(&each)))
            .unwrap_or(head.len());
        let rest = head.get(end..).unwrap_or_default().trim_start();
        let rest = if rest.starts_with(EXTRAS) {
            rest.split_once(EXTRAS_END)
                .map_or(<&str>::default(), |(_, after)| after)
        } else {
            rest
        }
        .trim();
        if rest.starts_with(DIRECT) {
            return Specifier(Box::default());
        }
        Specifier(rest.trim_matches(PARENTHESES).trim().into())
    }

    fn locating(&self, directory: Directory<'_>, relative: PatternPart<'_>) -> Reference {
        let mut parts: Vec<&str> = directory
            .0
            .split(SEPARATOR)
            .filter(|part| !part.is_empty())
            .collect();
        for part in relative.0.split(SEPARATOR) {
            if part.is_empty() || part == HERE {
                continue;
            }
            if part == UP {
                if parts.pop().is_none() {
                    return Reference::Unresolvable;
                }
            } else {
                parts.push(part);
            }
        }
        let mut location = String::new();
        for (place, part) in parts.iter().enumerate() {
            if place > 0 {
                location.push(SEPARATOR);
            }
            location.push_str(part);
        }
        Reference::Located(PackageLocation(location.into()))
    }

    fn file_of(
        &self,
        files: &[ryo_language::FilePath],
        manifest: &ManifestPath,
    ) -> Option<ryo_language::FileId> {
        match files.binary_search_by(|each| each.as_ref().cmp(&manifest.0)) {
            Ok(place) => Some(ryo_language::FileId::from(
                u32::try_from(place).unwrap_or(u32::MAX),
            )),
            // The search answers where the manifest would go: the run does not list it.
            Err(_) => None,
        }
    }

    fn causes_of(&self, packages: &PackageSet) -> Vec<Cause> {
        packages
            .refused
            .iter()
            .map(|refusal| {
                Cause(
                    format!(
                        "{}{CAUSE_SEPARATOR}{}",
                        refusal.manifest.0, refusal.reason.0
                    )
                    .into(),
                )
            })
            .collect()
    }

    fn members_of(&self, packages: &PackageSet) -> Vec<PackageMembership<ManifestPath>> {
        self.patterns
            .members_of(packages.packages.iter().map(|package| WorkspaceEntry {
                manifest: &package.manifest,
                directory: Directory::from(&package.manifest),
                members: &package.declared.members,
                excludes: &package.declared.excludes,
            }))
    }

    fn holdings_in(
        &self,
        files: &[ryo_language::FilePath],
        packages: &PackageSet,
    ) -> Wired<WorkspaceMembership> {
        // Preserve the original reader point used by manifest replays.
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PackageReader.holdings_in)
            )));
        let rows = self
            .members_of(packages)
            .into_iter()
            .filter_map(|membership| {
                Some(WorkspaceMembership {
                    workspace: self.file_of(files, &membership.workspace)?,
                    package: self.file_of(files, &membership.package)?,
                })
            })
            .collect();
        let result = Wired {
            rows,
            refused: self.causes_of(packages),
        };
        self.instruments.leave(mark, &[]);
        result
    }

    fn placed_in(
        &self,
        files: &[ryo_language::FilePath],
        packages: &PackageSet,
    ) -> Wired<FilePlacement> {
        // Preserve the original reader point used by manifest replays.
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PackageReader.placed_in)
            )));
        let mut rows = Vec::new();
        for (place, file) in files.iter().enumerate() {
            let path = ManifestPath(file.as_ref().into());
            let mut directory = Directory::from(&path);
            let owner = loop {
                if let Some(package) = packages
                    .packages
                    .iter()
                    .find(|package| Directory::from(&package.manifest) == directory)
                {
                    break Some(package);
                }
                if directory.0.is_empty() {
                    break None;
                }
                directory = above(directory);
            };
            if let Some(package) = owner
                && let Some(manifest) = self.file_of(files, &package.manifest)
            {
                rows.push(FilePlacement {
                    path: ryo_language::FileId::from(u32::try_from(place).unwrap_or(u32::MAX)),
                    package: manifest,
                });
            }
        }
        let result = Wired {
            rows,
            refused: self.causes_of(packages),
        };
        self.instruments.leave(mark, &[]);
        result
    }
}
