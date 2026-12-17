//! Components selected by the caller when opening a worker store.

/// Borrow submitted answers and the two trailing location columns.
pub mod answer_reader;
/// Packed answer rows reported per rule and file.
pub mod answer_rows;
/// Bind an answer location to each submitted row.
pub mod answer_writer;
/// Row deduplication and sorted unique-key iteration.
pub mod distinct;
/// Lazy per-column index storage and lookup.
pub mod kept_indexes;
/// Multi-piece population assembly, routing, and equality.
pub mod packed_population;
/// Sendable packed table blocks and schema interning.
pub mod packed_table;
/// Narrow word-encoding variants for packed columns.
pub mod packed_words;
/// Worker-local prepared step shapes and fill spares.
pub mod prepared_shape;
/// Worker-local store and `PackTablesServicePort` implementation.
pub mod store;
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

/// Positional reads over a packed block.
pub mod packed_reader;
