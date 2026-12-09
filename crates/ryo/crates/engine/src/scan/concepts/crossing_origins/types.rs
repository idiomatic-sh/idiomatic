//! Types for cross-file carry streams, cut frontiers, project table reads, and crossing numbering.

use crate::scan::concepts::answers::types::AbsentWord;
use crate::scan::concepts::outcomes::types::{BindingPlace, PartialRead};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{FileLanguage, RequestPlace};
use ryo_language::{Bytes, LanguageNumber, ManifestText, SourcePath};
use ryo_operators::FileBuffers;
use ryo_relations::FileId;
use ryo_symbols::{Dictionary, TextId};
use ryo_table::{ColumnNumber, Count, Tables};

/// Whether a stored project part can decide a pre-screen witness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WitnessAvailability {
    /// All rows are available, including a known empty part.
    Known,
    /// Part needs the later visit; discard any tentative rows.
    Unavailable,
}

/// Outcome of consulting one selected project layout during a file visit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProjectFileRead {
    /// Partial reads attributed to this layout.
    pub partial: Vec<PartialRead>,
    /// One for an actual successful in-visit layout read; zero for a slice-only read.
    pub visit_projects: Count,
}

/// Source identities borrowed for the duration of one `CrossFileSink::carry` call.
#[derive(Clone, Copy, Debug)]
pub struct CarrySource<'a> {
    /// Run-wide paths for decoding source file numbers.
    pub paths: &'a [SourcePath<'a>],
    /// Dictionary that produced the carried blocks.
    pub symbols: &'a Dictionary,
    /// Reserved reason word IDs in canonical order for the source language.
    pub reserved: &'a [TextId],
    /// Source absent word identity before spelling lookup.
    pub absent: AbsentWord,
    /// Source language selecting destination reason vocabulary.
    pub language: FileLanguage,
}

/// One distinct carried crossing table and its retained column ordinals.
#[derive(Debug)]
pub struct CarryTable<'t, T> {
    /// Block number assigned within this file's handover.
    pub block: CarriedBlock,
    /// Borrowed materialized table for this crossing.
    pub table: &'t T,
    /// Retained column ordinals read by cross-file consumers.
    pub retained: &'t [ColumnNumber],
}

impl<T> Clone for CarryTable<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for CarryTable<'_, T> {}

/// A carried block's dense number within one file's handover.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CarriedBlock(u32);

impl From<u32> for CarriedBlock {
    #[inline]
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<CarriedBlock> for u32 {
    #[inline]
    fn from(value: CarriedBlock) -> Self {
        value.0
    }
}

/// What one crossing input of a cut rule carries from one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CarriedInput {
    /// Packed block sent with this handover number.
    Block(CarriedBlock),
    /// No rows carried for this crossing in this file.
    Empty,
}

/// One cut rule's complete frontier contribution for one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CutFrontier<'a> {
    /// Rule ran: one input per crossing in cut order, plus dependent partial reads.
    Rows {
        /// Ordered crossing inputs matching the cut's crossings.
        inputs: &'a [CarriedInput],
        /// Partial reads affecting this rule's contribution.
        partial: &'a [PartialRead],
    },
    /// Proved empty in this file, carrying any dependent partial reads.
    Empty {
        /// Partial reads affecting this empty contribution.
        partial: &'a [PartialRead],
    },
    /// Rule required accepted syntax and the file's syntax was rejected.
    SyntaxRejected,
    /// Rule could not run in this file.
    Refused(&'a FileRefusal),
}

/// Deduplicated crossing projection number assigned within one worker and target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CrossingOutput(pub u32);

/// Erased source-level cross-file sink event forwarded inside `WorkerFile`.
pub(crate) enum SinkEvent<'a, 't, S>
where
    S: Tables,
{
    /// Stream all staged carried blocks in one call.
    Carry {
        /// Borrowed source identities.
        source: CarrySource<'a>,
        /// Worker buffers for packing.
        buffers: &'a mut FileBuffers<S>,
        /// File identifier.
        file: FileId,
        /// Staged carried tables.
        tables: &'a [CarryTable<'t, S::Table>],
    },
    /// Emit one cut rule's frontier.
    Frontier {
        /// File identifier.
        file: FileId,
        /// Canonical binding place.
        binding: BindingPlace,
        /// Request ordinal.
        request: RequestPlace,
        /// Frontier payload.
        part: CutFrontier<'a>,
    },
    /// Emit per-file project notes.
    Notes {
        /// File identifier.
        file: FileId,
        /// Language ordinal that produced notes.
        language: LanguageNumber,
        /// Notes bytes.
        notes: Bytes,
    },
    /// Emit manifest file text.
    Manifest {
        /// File identifier.
        file: FileId,
        /// Manifest text.
        text: ManifestText,
    },
}
