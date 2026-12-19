//! Interpret local paths, registry references and git origins.
use super::interface::RequirementsServicePort;
use crate::domain::packages::constants::SEPARATOR;
use crate::domain::packages::interface::RelativePathsServicePort;
use crate::domain::packages::types::{
    Binding, CatalogName, Directory, PackageName, RepositoryPath, Requirement, Spec, Version,
};
use crate::domain::requirements::constants::{
    ALIAS_PREFIX, CATALOG_PREFIX, FILE_MANIFEST, FILE_PREFIX, GIT_PREFIXES, GIT_SUFFIX,
    LINK_PREFIX, PATH_STARTS, URL_PREFIXES, WORKSPACE_PREFIX,
};
use ryo_language::PointName;
use ryo_language::{DependencyKind, DependencyOrigin, Instruments, Optionality};
/// The selected project policies for requirements.
#[derive(Clone)]
pub(super) struct RequirementsService<I, P> {
    /// Observer attached to this worker.
    instruments: I,
    /// Selected package path rules.
    packages: P,
}
impl<I, P> RequirementsService<I, P>
where
    I: Instruments,
{
    /// Retain the root selections.
    pub(super) const fn new(instruments: I, packages: P) -> Self {
        Self {
            instruments,
            packages,
        }
    }
}
/// Directory named by `spec` (`file:`, `link:`, `./`, `../`).
fn directory_of(spec: Spec<'_>) -> Option<RepositoryPath<'_>> {
    let text = spec.0.trim();
    text.strip_prefix(FILE_PREFIX)
        .or_else(|| text.strip_prefix(LINK_PREFIX))
        .or_else(|| {
            PATH_STARTS
                .iter()
                .any(|start| text.starts_with(start))
                .then_some(text)
        })
        .map(RepositoryPath)
}

/// Infers `DependencyOrigin` from `spec`.
fn origin_of(spec: Spec<'_>) -> DependencyOrigin {
    let text = spec.0.trim();
    if text.starts_with(WORKSPACE_PREFIX) {
        DependencyOrigin::Workspace
    } else if directory_of(spec).is_some() {
        DependencyOrigin::Path
    } else if GIT_PREFIXES.iter().any(|prefix| text.starts_with(prefix)) {
        DependencyOrigin::Git
    } else if URL_PREFIXES.iter().any(|prefix| text.starts_with(prefix)) {
        if text.split('#').next().unwrap_or(text).ends_with(GIT_SUFFIX) {
            DependencyOrigin::Git
        } else {
            DependencyOrigin::Url
        }
    } else if !text.starts_with(ALIAS_PREFIX)
        && !text.starts_with('@')
        && text.split('#').next().is_some_and(|repository| {
            repository.split('/').count() == 2 && !repository.contains(' ')
        })
    {
        DependencyOrigin::Git
    } else {
        DependencyOrigin::Registry
    }
}

impl<I: Instruments, P: RelativePathsServicePort> RequirementsServicePort
    for RequirementsService<I, P>
{
    fn requirement(
        &self,
        base: Directory<'_>,
        binding: Binding<'_>,
        spec: Spec<'_>,
        kind: DependencyKind,
        optional: Optionality,
    ) -> Requirement {
        let _span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(RequirementsService.requirement)
        )));

        if let Some(name) = spec.0.strip_prefix(CATALOG_PREFIX) {
            return Requirement {
                binding: PackageName(binding.0.into()),
                package: PackageName(binding.0.into()),
                target: None,
                kind,
                optional,
                origin: DependencyOrigin::Registry,
                catalog: Some(CatalogName(name.trim().into())),
                spec: Version(spec.0.into()),
                written_catalog: Version(spec.0.into()),
            };
        }
        let name = spec
            .0
            .strip_prefix(ALIAS_PREFIX)
            .map_or(binding.0, |alias| {
                alias
                    .rsplit_once('@')
                    .filter(|(name, _)| !name.is_empty())
                    .map_or(alias, |(name, _)| name)
            });
        Requirement {
            binding: PackageName(binding.0.into()),
            package: PackageName(name.into()),
            origin: origin_of(spec),
            target: directory_of(spec).map(|path| {
                self.packages.relative(
                    base,
                    RepositoryPath(&format!(
                        "{}{SEPARATOR}{FILE_MANIFEST}",
                        path.0.trim_end_matches(SEPARATOR)
                    )),
                )
            }),
            kind,
            optional,
            catalog: None,
            spec: Version(spec.0.into()),
            written_catalog: Version(Box::default()),
        }
    }
}
