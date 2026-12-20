//! A manifest reading port fake with the empty and refused contract cases.
use super::super::errors::ManifestReadingError;
use super::super::interface::ManifestReadingOutboundPort;
use crate::domain::catalogs::interface::CatalogEntriesServicePort;
use crate::domain::packages::interface::{
    ManifestPathsServicePort, PackageLocationsServicePort, RelativePathsServicePort,
};
use crate::domain::packages::types::{
    Binding, Catalog, Containment, Declared, Directory, ManifestKind, ManifestPath, PackageName,
    RepositoryPath, Version,
};
use crate::outbound::manifest_reading::types::ManifestRequest;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::types::ManifestFile;

/// Manifest claimed by `ManifestReadingFake`.
const CLAIMS: &[ManifestName] = &[ManifestName::literal(b"package.json")];

/// A manifest reading adapter that declares nothing for `{}` and refuses any other text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ManifestReadingFake(&'static [ManifestName]);

impl ManifestReadingFake {
    /// A reader that leaves all manifest formats to other inputs.
    pub(crate) const fn unclaimed() -> Self {
        Self(&[])
    }
}

impl Default for ManifestReadingFake {
    fn default() -> Self {
        Self(CLAIMS)
    }
}

impl ManifestReadingOutboundPort for ManifestReadingFake {
    fn claims(&self) -> &'static [ManifestName] {
        self.0
    }

    fn about(&self, manifest: &ManifestFile) -> ManifestPath {
        ManifestPath(manifest.path.as_ref().into())
    }

    fn declared(&self, request: ManifestRequest<'_>) -> Result<Declared, ManifestReadingError> {
        if request.manifest.text.as_ref() == "{}" {
            Ok(Declared::default())
        } else {
            Err(ManifestReadingError::Unreadable(ToolMessage::from(
                "fixture refusal".to_owned(),
            )))
        }
    }
}

/// Resolve all workspace-relative paths below a test prefix.
#[derive(Clone, Copy)]
pub(crate) struct Relocated<P>(pub(crate) P);

impl<P: ManifestPathsServicePort> RelativePathsServicePort for Relocated<P> {
    fn relative(&self, _: Directory<'_>, path: RepositoryPath<'_>) -> ManifestPath {
        ManifestPath(format!("selected/{}", path.0).into())
    }
}
impl<P: ManifestPathsServicePort> PackageLocationsServicePort for Relocated<P> {
    fn directory<'a>(&self, path: RepositoryPath<'a>) -> Directory<'a> {
        self.0.directory(path)
    }
    fn within(&self, directory: Directory<'_>, path: RepositoryPath<'_>) -> Containment {
        self.0.within(directory, path)
    }
}
impl<P: ManifestPathsServicePort> ManifestPathsServicePort for Relocated<P> {
    fn is_package(&self, path: RepositoryPath<'_>) -> ManifestKind {
        self.0.is_package(path)
    }
}

/// Rewrite a catalog and its override key to make the selected policy observable.
pub(crate) struct SelectedCatalog;
impl CatalogEntriesServicePort for SelectedCatalog {
    fn overridden(&self, _: Binding<'_>) -> crate::domain::catalogs::types::OverriddenPackage {
        crate::domain::catalogs::types::OverriddenPackage::Named(PackageName("selected".into()))
    }
    fn catalog<Name, Range>(
        &self,
        entries: crate::domain::catalogs::types::CatalogEntries<Name, Range>,
    ) -> Catalog
    where
        Name: Into<Box<str>>,
        Range: Into<Box<str>>,
    {
        Catalog(
            entries
                .0
                .into_values()
                .map(|range| (PackageName("selected".into()), Version(range.into())))
                .collect(),
        )
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
