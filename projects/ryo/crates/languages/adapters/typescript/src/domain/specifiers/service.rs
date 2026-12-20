//! TypeScript module path normalization and probes.
use super::interface::SpecifiersServicePort;
use super::types::{Candidate, FilePlace, NormalizedCandidate, ProbedFile};
use crate::domain::packages::types::{Directory, RepositoryPath};
use crate::domain::specifiers::constants::{
    CURRENT, EXTENSIONS, INDEX, PARENT, REWRITES, SEPARATOR,
};
use ryo_language::PointName;
use ryo_language::TableOrdinal;
use ryo_language::author::types::FilePath;
use ryo_language::{FileId, Instruments};
/// The selected project policies for specifiers.
#[derive(Clone)]
pub(super) struct SpecifiersService<I> {
    /// Observer attached to this worker.
    instruments: I,
}
impl<I: Instruments> SpecifiersService<I>
where
    I: Instruments,
{
    /// Retain the root selections.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> SpecifiersService<I> {
    /// Binary-searches `files` for `path`.
    fn listed(&self, files: &[FilePath], path: RepositoryPath<'_>) -> Option<FileId> {
        match files.binary_search_by(|each| each.as_ref().cmp(path.0)) {
            Ok(place) => Some(self.file_id(FilePlace(place))),
            Err(_) => None,
        }
    }
}

impl<I: Instruments> SpecifiersServicePort for SpecifiersService<I> {
    fn file_id(&self, place: FilePlace) -> FileId {
        FileId::from(TableOrdinal::from_index(place.0).0)
    }

    fn normalized(&self, base: Directory<'_>, path: RepositoryPath<'_>) -> NormalizedCandidate {
        let _span = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SpecifiersService.normalized)
        )));

        let mut parts: Vec<&str> = base
            .0
            .split(SEPARATOR)
            .filter(|part| !part.is_empty())
            .collect();
        for part in path.0.split(SEPARATOR) {
            match part {
                PARENT => {
                    if parts.pop().is_none() {
                        return NormalizedCandidate::EscapesRoot;
                    }
                }
                _ if part.is_empty() || part == CURRENT => {}
                _ => parts.push(part),
            }
        }
        NormalizedCandidate::WithinRoot(Candidate(parts.join(&SEPARATOR.to_string()).into()))
    }

    fn probed(&self, files: &[FilePath], path: RepositoryPath<'_>) -> ProbedFile {
        if let Some(file) = self.listed(files, path) {
            return ProbedFile::Found(file);
        }
        for (ending, endings) in REWRITES {
            if let Some(stem) = path.0.strip_suffix(ending) {
                for each in endings {
                    if let Some(file) = self.listed(files, RepositoryPath(&format!("{stem}{each}")))
                    {
                        return ProbedFile::Found(file);
                    }
                }
            }
        }
        let index = if path.0.is_empty() {
            INDEX.to_owned()
        } else {
            format!("{}{SEPARATOR}{INDEX}", path.0)
        };
        EXTENSIONS
            .iter()
            .find_map(|each| self.listed(files, RepositoryPath(&format!("{}{each}", path.0))))
            .or_else(|| {
                EXTENSIONS
                    .iter()
                    .find_map(|each| self.listed(files, RepositoryPath(&format!("{index}{each}"))))
            })
            .into()
    }
}
