//! Worker services and handles assembled by the application composition roots.

/// Packed answer rows reported per rule and file.
pub mod answer_rows;
/// Row deduplication and sorted unique-key iteration.
pub mod distinct;
/// Lazy per-column index storage and lookup.
pub mod kept_indexes;
/// Sendable packed table blocks and schema interning.
pub mod packed_table;
/// Narrow word-encoding variants for packed columns.
pub mod packed_words;
/// Multi-piece population assembly, routing, and equality.
pub mod population;
/// Worker-local prepared step shapes and fill spares.
pub mod prepared_shape;
/// Worker-local store and `PackTables` implementation.
pub mod store;
/// Run-wide store factory and `StoreFactory` implementation.
pub mod stores;
/// `Copy` column cursors and lent-column translation cache.
pub mod worker_column;
/// `Copy` table readers, piece iterators, and raw fill readers.
pub mod worker_reader;
/// Worker-local shared room and cached piece postings.
pub mod worker_room;
/// Worker-local table handle and storage variants.
pub mod worker_table;
/// Table writers, language fillers, and validated fills.
pub mod worker_writer;
