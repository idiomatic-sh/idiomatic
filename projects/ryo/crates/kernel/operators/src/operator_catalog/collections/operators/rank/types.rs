//! The first authored layer for each distinct vocabulary spelling.
use ryo_table::table::types::CellWord;

/// Group lookup keys own the exact bytes used during preparation.
#[derive(Debug, Hash, PartialEq, Eq)]
pub(crate) struct RankSpelling(pub Box<[u8]>);

impl std::borrow::Borrow<[u8]> for RankSpelling {
    fn borrow(&self) -> &[u8] {
        &self.0
    }
}

/// Unranked spellings are absent from the prepared map.
#[derive(Debug, Default)]
pub(crate) struct RankLayers(pub rustc_hash::FxHashMap<RankSpelling, CellWord>);
