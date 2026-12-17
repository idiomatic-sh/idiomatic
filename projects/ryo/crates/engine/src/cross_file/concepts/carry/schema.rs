//! Validate reserved vocabulary alignment before translating any cells.

use crate::cross_file::types::Handover;
use crate::scan::concepts::crossing_origins::types::CarrySource;
use crate::scan::types::FileLanguage;
use rustc_hash::FxHashMap;
use ryo_relations::cells::types::FileId;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::errors::TableError;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
/// Per-source mapper translating scan-side file and symbol IDs into a worker's [`Handover`].
pub(crate) struct SourceNumbers<'a, S, I>
where
    S: Tables,
{
    /// Source file paths, dictionary, reserved reasons, and absent identity.
    pub source: CarrySource<'a>,
    /// Resolve the destination spelling.
    pub dictionaries: &'a I,
    /// Destination worker handover owning transfer-world paths and words.
    pub handover: &'a mut Handover<S>,
    /// Per-source memoized file ID translations.
    pub files: FxHashMap<FileId, CellWord>,
    /// Per-source memoized word ID translations (pre-seeded with reserved reasons).
    pub words: FxHashMap<TextId, CellWord>,
}

impl<'a, S: Tables, I> TryFrom<(&'a I, CarrySource<'a>, &'a mut Handover<S>)>
    for SourceNumbers<'a, S, I>
{
    type Error = TableError;
    fn try_from(
        (dictionaries, source, handover): (&'a I, CarrySource<'a>, &'a mut Handover<S>),
    ) -> Result<Self, TableError> {
        let mut words = FxHashMap::default();
        let dst_reasons: &[TextId] = match source.language {
            FileLanguage::Claimed(lang) => handover
                .reserved_reasons
                .get(&lang)
                .map_or(&[][..], Vec::as_slice),
            FileLanguage::Unclaimed => &[],
        };
        if source.reserved.len() != dst_reasons.len() {
            let offending = source
                .reserved
                .get(dst_reasons.len())
                .map_or(CellWord::from(u64::MAX), |&id| {
                    CellWord::from(u64::from(u32::from(id)))
                });
            return Err(TableError::UnboundWord { word: offending });
        }
        for (idx, &src_id) in source.reserved.iter().enumerate() {
            if let Some(&dst_id) = dst_reasons.get(idx) {
                let _prev = words.insert(src_id, CellWord::from(u64::from(u32::from(dst_id))));
            }
        }
        Ok(Self {
            dictionaries,
            source,
            handover,
            files: FxHashMap::default(),
            words,
        })
    }
}
