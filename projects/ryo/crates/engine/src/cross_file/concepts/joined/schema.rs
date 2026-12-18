//! Validate file ordinals before numbering a path.
use super::types::InventoryPresence;
use super::types::ShardPaths;
use crate::scan::errors::FileRefusal;
use ryo_language::author::types::FilePath;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::steps::types::RelationInput;
use ryo_relations::cells::types::FileId;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::Count;
/// Validated ordinal for one file in a joined numbering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CheckedFileId(pub FileId);
impl TryFrom<Count> for CheckedFileId {
    type Error = TableError;
    fn try_from(ordinal: Count) -> Result<Self, Self::Error> {
        u32::try_from(usize::from(ordinal))
            .map(FileId::from)
            .map(Self)
            .map_err(|_err| TableError::TooManyRows)
    }
}
impl TryFrom<(&mut ShardPaths<'_>, &FilePath)> for CheckedFileId {
    type Error = FileRefusal;
    fn try_from((paths, path): (&mut ShardPaths<'_>, &FilePath)) -> Result<Self, Self::Error> {
        if let Some(&id) = paths.base_path_ids.get(path) {
            return Ok(Self(id));
        }
        if let Some(&id) = paths.extra_path_ids.get(path) {
            return Ok(Self(id));
        }
        let next = Self::try_from(Count::from(&*paths))
            .map_err(FileRefusal::Table)?
            .0;
        paths.extra_paths.push(path.clone());
        let _prev = paths.extra_path_ids.insert(path.clone(), next);
        Ok(Self(next))
    }
}

impl From<&[FilePath]> for InventoryPresence {
    fn from(paths: &[FilePath]) -> Self {
        if paths.is_empty() {
            Self::Empty
        } else {
            Self::NonEmpty
        }
    }
}

/// Native extent for any cross-file relation input (always filled — no open syntax tree).
#[derive(Clone, Copy, Debug)]
pub(crate) struct CrossFileExtent(pub NativeExtent);

impl From<RelationInput> for CrossFileExtent {
    fn from(_relation: RelationInput) -> Self {
        Self(NativeExtent::Filled)
    }
}
