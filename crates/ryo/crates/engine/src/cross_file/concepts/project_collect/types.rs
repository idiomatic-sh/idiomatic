//! Typed `RowWriter` collector staging emitted rows and partials without naming `Relation::*`.

use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::population::types::InventoryInputsDigest;
use crate::cross_file::types::{ProjectInputs, RequestFile};
use crate::scan::errors::PartialCause;
use ryo_language::ByteSlice;
use ryo_relations::{FileId, Missing, Relation, RelationsItem, ReportText, Rows};
use ryo_table::Tables;

/// Internal 128-bit digest accumulator for closed project input fingerprinting.
pub(crate) struct DigestState(pub [u64; 2]);

impl DigestState {
    /// Starts a new deterministic 128-bit digest state.
    pub(crate) const fn new() -> Self {
        Self([0xCBF2_9CE4_8422_2325_u64, 0x8422_2325_CBF2_9CE4_u64])
    }

    /// Mixes one domain-tagged byte slice with length-prefixing into the digest state.
    pub(crate) fn mix(&mut self, tag: DigestTag, bytes: ByteSlice<'_>) {
        const P0: u64 = 0x9E37_79B9_7F4A_7C15_u64;
        const P1: u64 = 0xBF58_476D_1CE4_E5B9_u64;
        let tag_u64 = match tag {
            DigestTag::InventoryPath => 1_u64,
            DigestTag::Read => 2_u64,
            DigestTag::NoteLanguage => 3_u64,
            DigestTag::NoteBytes => 4_u64,
            DigestTag::NoteAbsent => 5_u64,
            DigestTag::ManifestText => 6_u64,
            DigestTag::ManifestAbsent => 7_u64,
            DigestTag::UnreadPath => 8_u64,
            DigestTag::UnreadReason => 9_u64,
            DigestTag::AbsentPath => 10_u64,
            DigestTag::MissingSlot => 11_u64,
        };
        let raw: &[u8] = bytes.into();
        let len = u64::try_from(raw.len()).unwrap_or(u64::MAX);
        self.0[0] = (self.0[0] ^ tag_u64).wrapping_mul(P0) ^ len;
        self.0[1] = self.0[1].rotate_left(13_u32).wrapping_add(tag_u64) ^ len.wrapping_mul(P1);
        for &byte in raw {
            self.0[0] = (self.0[0] ^ u64::from(byte)).wrapping_mul(P0);
            self.0[1] = (self.0[1].rotate_left(7_u32) ^ u64::from(byte)).wrapping_mul(P1);
        }
    }

    /// Computes a deterministic 128-bit digest over inventory read state, notes, and manifests.
    pub(crate) fn digest_inventory<S>(
        inputs: &ProjectInputs<'_>,
        inventory_files: &[RequestFile<'_>],
        joined: &JoinedHandovers<S>,
    ) -> InventoryInputsDigest
    where
        S: Tables,
    {
        let mut state = Self::new();
        for (idx, inv_path) in inputs.inventory.iter().enumerate() {
            state.mix(
                DigestTag::InventoryPath,
                ByteSlice::from(inv_path.as_ref().as_bytes()),
            );
            match inventory_files.get(idx) {
                Some(RequestFile::Read { file, .. }) => {
                    state.mix(DigestTag::Read, ByteSlice::default());
                    if let Some(entry) = joined.notes.get(file) {
                        let lang_bytes = u32::from(entry.language).to_le_bytes();
                        state.mix(DigestTag::NoteLanguage, ByteSlice::from(&lang_bytes[..]));
                        state.mix(DigestTag::NoteBytes, entry.bytes.as_slice());
                    } else {
                        state.mix(DigestTag::NoteAbsent, ByteSlice::default());
                    }
                    if let Some(text) = joined.manifests.get(file) {
                        state.mix(
                            DigestTag::ManifestText,
                            ByteSlice::from(text.as_ref().as_bytes()),
                        );
                    } else {
                        state.mix(DigestTag::ManifestAbsent, ByteSlice::default());
                    }
                }
                Some(RequestFile::Unread { refused, .. }) => {
                    state.mix(
                        DigestTag::UnreadPath,
                        ByteSlice::from(refused.path.as_ref().as_bytes()),
                    );
                    state.mix(
                        DigestTag::UnreadReason,
                        ByteSlice::from(refused.reason.as_ref().as_bytes()),
                    );
                }
                Some(RequestFile::Absent { path, .. }) => {
                    state.mix(
                        DigestTag::AbsentPath,
                        ByteSlice::from(path.as_ref().as_bytes()),
                    );
                }
                None => {
                    state.mix(DigestTag::MissingSlot, ByteSlice::default());
                }
            }
        }
        InventoryInputsDigest(state.0)
    }
}

/// Domain-separating tag mixed before each field of an inventory inputs digest.
#[derive(Clone, Copy)]
pub(crate) enum DigestTag {
    /// Repository-relative path in `ProjectInputs.inventory`.
    InventoryPath,
    /// Slot read successfully.
    Read,
    /// Language number claiming a file's notes.
    NoteLanguage,
    /// Opaque file note bytes.
    NoteBytes,
    /// File had no recorded notes.
    NoteAbsent,
    /// Recorded manifest text.
    ManifestText,
    /// File had no recorded manifest.
    ManifestAbsent,
    /// Path of an unread file refusal.
    UnreadPath,
    /// Reason text of an unread file refusal.
    UnreadReason,
    /// Path of an absent inventory slot.
    AbsentPath,
    /// Missing inventory file entry past `inventory_files.len()`.
    MissingSlot,
}

/// Whether a cached closed population's recorded entry observations still match live state.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObservationFreshness {
    /// Live entry observations match the cached population verbatim.
    Fresh,
    /// At least one observed entry changed since the population was cached.
    Stale,
}

/// Uninterpreted 64-bit payload staged from `RowWriter` before translation to store cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RawWord(pub u64);

/// Buffered raw row emitted by `RowWriter` during closed or precollected project reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StagedRow {
    /// Target catalog relation.
    pub relation: Relation,
    /// Raw 64-bit cell payloads translated before reaching store writers.
    pub words: Box<[RawWord]>,
}

/// Raw partial report buffered by [`ProjectRowCollector`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StagedPartial {
    /// Target catalog relation.
    pub relation: Relation,
    /// File ordinal (`None` for repository scope).
    pub file: Option<FileId>,
    /// Explanatory sentence.
    pub cause: PartialCause,
    /// Missing scope.
    pub missing: Missing,
}

/// Implements `RowWriter` across all catalog relations via `each_relation!` and `RelationsItem`.
#[derive(Default, Debug)]
pub(crate) struct ProjectRowCollector {
    /// Emitted rows in call order.
    pub rows: Vec<StagedRow>,
    /// Emitted partial reports in call order.
    pub partials: Vec<StagedPartial>,
}

impl ProjectRowCollector {
    /// Records one typed relation row via its [`RelationsItem`] trait methods.
    fn record_row<R>(&mut self, row: R::Row)
    where
        R: RelationsItem,
        ryo_relations::CatalogMembership: From<[R; 0]>,
    {
        let relation = R::relation();
        let raw = R::words(row);
        let words: Box<[RawWord]> = raw
            .as_ref()
            .iter()
            .map(|&word| RawWord(u64::from(word)))
            .collect();
        self.rows.push(StagedRow { relation, words });
    }

    /// Records a repository-scoped partial report.
    fn record_partial<R>(&mut self, report: ReportText<'_>, missing: Missing)
    where
        R: RelationsItem,
        ryo_relations::CatalogMembership: From<[R; 0]>,
    {
        self.partials.push(StagedPartial {
            relation: R::relation(),
            file: None,
            cause: PartialCause::from(<&str>::from(report).to_owned()),
            missing,
        });
    }

    /// Records a file-scoped partial report.
    fn record_partial_at<R>(&mut self, file: FileId, report: ReportText<'_>, missing: Missing)
    where
        R: RelationsItem,
        ryo_relations::CatalogMembership: From<[R; 0]>,
    {
        self.partials.push(StagedPartial {
            relation: R::relation(),
            file: Some(file),
            cause: PartialCause::from(<&str>::from(report).to_owned()),
            missing,
        });
    }
}

/// Expands `Rows<Row>` for every catalog relation using `RelationsItem`.
macro_rules! impl_collector_rows {
    ( $( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::$module::$row> for ProjectRowCollector {
                fn write(&mut self, row: ::ryo_relations::$module::$row) {
                    self.record_row::<::ryo_relations::$module::$item>(row);
                }

                fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
                    self.record_partial::<::ryo_relations::$module::$item>(report, missing);
                }

                fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
                    self.record_partial_at::<::ryo_relations::$module::$item>(file, report, missing);
                }
            }
        )* )*
    };
}

ryo_relations::each_relation!(impl_collector_rows);
