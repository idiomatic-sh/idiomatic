//! Readiness verdict and per-file `Locate` cache types.

use crate::cross_file::constants::CROSS_FILE_LOCATE_NEXT_FILE;
use crate::cross_file::types::CrossFilePartial;
use crate::scan::concepts::answers::types::AnswerPlace;
use crate::scan::concepts::completeness::types::IncompleteRead;
use crate::scan::types::FileBytes;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::FilePath;
use ryo_relations::FileId;
use ryo_table::Offset;
use ryo_tree::{Line, LineColumn, Locate, Place, PlaceBytes};

/// Readiness outcome of inspecting a request's frontiers, project partials, and skipped files.
#[derive(Debug)]
pub(crate) enum ReadinessVerdict {
    /// Rule is withheld (empty listed request with frontier, or every listed file syntax-rejected).
    Withheld {
        /// Ordered partials including withheld-skip diagnostics.
        partial: Vec<CrossFilePartial>,
        /// Sorted syntax-rejected files (empty for empty-listed withheld case).
        skipped: Vec<FilePath>,
    },
    /// Rule is ready to evaluate over its joined inputs.
    Ready {
        /// Ordered partial reads carried onto the rule answer.
        partial: Vec<CrossFilePartial>,
        /// Sorted syntax-rejected files.
        skipped: Vec<FilePath>,
        /// Plan-node incomplete reads fed to `restrict_uncertain`.
        incomplete: Vec<IncompleteRead>,
    },
}

/// Per-shard locator cache keeping one `Locate` clone per file ID and calling `next_file` once.
pub(crate) struct LocateCache<L> {
    /// Template locator cloned once per newly seen file.
    template: L,
    /// Active per-file locators keyed by joined file ordinal.
    per_file: FxHashMap<FileId, L>,
}

impl<L> LocateCache<L>
where
    L: Locate + Clone,
{
    /// Starts an empty per-file locator cache from `template`.
    pub(crate) fn new(template: L) -> Self {
        Self {
            template,
            per_file: FxHashMap::default(),
        }
    }

    /// Locates byte `offset` in `file` using `bytes`, calling `next_file` once on first visit.
    pub(crate) fn locate<I>(
        &mut self,
        file: FileId,
        bytes: FileBytes<'_>,
        offset: Offset,
        instruments: &I,
    ) -> AnswerPlace
    where
        I: Instruments,
    {
        let locator = self.per_file.entry(file).or_insert_with(|| {
            let start = instruments.enter(CROSS_FILE_LOCATE_NEXT_FILE);
            let mut cloned = self.template.clone();
            cloned.next_file();
            instruments.leave(start, &[]);
            cloned
        });
        let raw: &[u8] = bytes.into();
        match locator.place_of(PlaceBytes::from(raw), offset) {
            Place::At { line, column } => AnswerPlace { line, column },
            Place::Missing => AnswerPlace {
                line: Line::from(0_u32),
                column: LineColumn::from(0_u32),
            },
        }
    }
}
