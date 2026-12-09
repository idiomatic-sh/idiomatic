//! Private sub-concepts decomposing the store's tables implementation.

/// Packed answer rows reported per rule and file.
pub(crate) mod answer_rows;
/// Row deduplication and sorted unique-key iteration.
pub(crate) mod distinct;
/// Lazy per-column index storage and lookup.
pub(crate) mod kept_indexes;
/// Sendable packed table blocks and schema interning.
pub(crate) mod packed_table;
/// Narrow word-encoding variants for packed columns.
pub(crate) mod packed_words;
/// Multi-piece population assembly, routing, and equality.
pub(crate) mod population;
/// Worker-local prepared step shapes and fill spares.
pub(crate) mod prepared_shape;
/// Worker-local store and `PackTables` implementation.
pub(crate) mod store;
/// Run-wide store factory and `StoreFactory` implementation.
pub(crate) mod stores;
/// `Copy` column cursors and lent-column translation cache.
pub(crate) mod worker_column;
/// `Copy` table readers, piece iterators, and raw fill readers.
pub(crate) mod worker_reader;
/// Worker-local shared room and cached piece postings.
pub(crate) mod worker_room;
/// Worker-local table handle and storage variants.
pub(crate) mod worker_table;
/// Table writers, language fillers, and validated fills.
pub(crate) mod worker_writer;
