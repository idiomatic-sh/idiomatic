//! The `packages` service: free functions named by verb that read the requirements of a package, find the packages a repository's
//! manifests hold and need, and place each file in one, with no IO and no ports. A name is normalized as PEP 503 does it: lower case,
//! each run of `-`, `_` and `.` one `-`. A requirement is a PEP 508 string, `name[extras] (>=1) ; marker`, read for its name and marker.

use super::constants::{
    CAUSE_SEPARATOR, DIRECT, FILE_SCHEME, GIT_SCHEME, JOINER, MARKER, NO_MARKER, PARTS, ROOT, UP,
};
use super::constants::{EXTRAS, EXTRAS_END, PARENTHESES};
use super::interface::Packages;
use super::types::{
    Cause, FilePlacement, ManifestPath, Marker, Normalized, PackageLocation, PackageMembership,
    PackageName, PackageSet, Parsed, Reference, Specifier, Wired, WorkspaceMembership, Written,
};
use crate::domain::patterns::constants::{HERE, SEPARATOR};
use crate::domain::patterns::interface::Patterns as _;
use crate::domain::patterns::service::PatternsService;

use crate::domain::patterns::types::{Directory, Matching, Pattern, PatternPart};

/// The directory above `directory`; the root above the root.
fn above(directory: Directory<'_>) -> Directory<'_> {
    Directory(
        directory
            .0
            .rsplit_once(SEPARATOR)
            .map_or(ROOT, |(above, _)| above),
    )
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

/// The `packages` concept's implementation.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PackagesService;

impl Packages for PackagesService {
    type Reader<'i, I: ryo_language::Instruments + 'i> = super::types::PackageReader<'i, I>;

    fn reader<'i, I>(&self, instruments: &'i I) -> Self::Reader<'i, I>
    where
        I: ryo_language::Instruments,
    {
        super::types::PackageReader { instruments }
    }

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
                PackagesService.url_origin(PatternPart(url))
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
            name: PackagesService.normalized(&written),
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

    fn directory_of<'a>(&self, manifest: &'a ManifestPath) -> Directory<'a> {
        Directory(
            manifest
                .0
                .rsplit_once(SEPARATOR)
                .map_or(ROOT, |(directory, _)| directory),
        )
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

    fn members_of(&self, packages: &PackageSet) -> Vec<PackageMembership> {
        let mut found = Vec::new();
        for workspace in &packages.packages {
            if workspace.declared.members.is_empty() {
                continue;
            }
            let base = PackagesService.directory_of(&workspace.manifest);
            for member in &packages.packages {
                if member.manifest == workspace.manifest {
                    continue;
                }
                let Some(inside) = within(base, PackagesService.directory_of(&member.manifest))
                else {
                    continue;
                };
                let named_by = |patterns: &[Pattern]| {
                    patterns.iter().any(|pattern| {
                        PatternsService.matches_directory(pattern, inside) == Matching::Matches
                    })
                };
                if named_by(&workspace.declared.members) && !named_by(&workspace.declared.excludes)
                {
                    found.push(PackageMembership {
                        workspace: workspace.manifest.clone(),
                        package: member.manifest.clone(),
                    });
                }
            }
        }
        found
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

    fn named(
        &self,
        symbols: &mut ryo_language::Symbols,
        text: ryo_language::NameText<'_>,
    ) -> ryo_language::Symbol {
        ryo_language::SymbolTable::intern_derived(
            &ryo_language::SymbolTableService,
            symbols,
            ryo_language::ByteSlice::from(&[][..]),
            text,
        )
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
}

impl<I: ryo_language::Instruments> super::interface::ReadPackages
    for super::types::PackageReader<'_, I>
{
    fn holdings_in(
        &self,
        files: &[ryo_language::FilePath],
        packages: &PackageSet,
    ) -> Wired<WorkspaceMembership> {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(PackageReader.holdings_in)
            )));
        let rows = PackagesService
            .members_of(packages)
            .into_iter()
            .filter_map(|membership| {
                Some(WorkspaceMembership {
                    workspace: PackagesService.file_of(files, &membership.workspace)?,
                    package: PackagesService.file_of(files, &membership.package)?,
                })
            })
            .collect();
        let result = Wired {
            rows,
            refused: PackagesService.causes_of(packages),
        };
        self.instruments.leave(mark, &[]);
        result
    }

    fn placed_in(
        &self,
        files: &[ryo_language::FilePath],
        packages: &PackageSet,
    ) -> Wired<FilePlacement> {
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
            let mut directory = PackagesService.directory_of(&path);
            let owner =
                loop {
                    if let Some(package) = packages.packages.iter().find(|package| {
                        PackagesService.directory_of(&package.manifest) == directory
                    }) {
                        break Some(package);
                    }
                    if directory.0.is_empty() {
                        break None;
                    }
                    directory = above(directory);
                };
            if let Some(package) = owner
                && let Some(manifest) = PackagesService.file_of(files, &package.manifest)
            {
                rows.push(FilePlacement {
                    path: ryo_language::FileId::from(u32::try_from(place).unwrap_or(u32::MAX)),
                    package: manifest,
                });
            }
        }
        let result = Wired {
            rows,
            refused: PackagesService.causes_of(packages),
        };
        self.instruments.leave(mark, &[]);
        result
    }
}
