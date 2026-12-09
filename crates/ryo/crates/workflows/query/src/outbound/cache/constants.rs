//! Constants and closed measuring-vocabulary literals for the `cache` port.

use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};

/// Maximum number of request scopes retained in a cache store.
pub const MAX_KEPT_SCOPES: usize = 8;

/// Byte length of a [`super::types::KeptKey`] digest.
pub const KEPT_KEY_BYTES: usize = 16;

/// Measuring point recorded around [`super::interface::CachePort::read`].
pub(crate) const CACHE_READ_POINT: PointName = const { point_literal(b"cache.read") };

/// Measuring point recorded around reading the on-disk cache file.
pub(crate) const CACHE_READ_IO_POINT: PointName = const { point_literal(b"cache.read.io") };

/// Measuring point recorded around decoding on-disk cache bytes.
pub(crate) const CACHE_READ_DECODE_POINT: PointName = const { point_literal(b"cache.read.decode") };

/// Measuring point recorded around [`super::interface::CachePort::keep`].
pub(crate) const CACHE_KEEP_POINT: PointName = const { point_literal(b"cache.keep") };

/// Measuring point recorded around encoding cache bytes for disk persistence.
pub(crate) const CACHE_KEEP_ENCODE_POINT: PointName = const { point_literal(b"cache.keep.encode") };

/// Measuring point recorded around atomic temporary file write, sync, and rename.
pub(crate) const CACHE_KEEP_IO_POINT: PointName = const { point_literal(b"cache.keep.io") };

/// Count name reporting how many scopes were loaded or published.
pub(crate) const CACHE_SCOPES_COUNT: CountName = const { count_literal(b"scopes") };

/// Outcome recorded when a nonempty snapshot was read.
pub(crate) const CACHE_LOADED_OUTCOME: OutcomeName = const { outcome_literal(b"loaded") };

/// Outcome recorded when a store read answered an empty snapshot.
pub(crate) const CACHE_EMPTY_OUTCOME: OutcomeName = const { outcome_literal(b"empty") };

/// Outcome recorded when updated bytes were persisted.
pub(crate) const CACHE_WRITTEN_OUTCOME: OutcomeName = const { outcome_literal(b"written") };

/// Outcome recorded when encoded bytes matched the store and no write occurred.
pub(crate) const CACHE_UNCHANGED_OUTCOME: OutcomeName = const { outcome_literal(b"unchanged") };

/// Outcome recorded when a read or keep returned [`super::errors::CacheError`].
pub(crate) const CACHE_REFUSED_OUTCOME: OutcomeName = const { outcome_literal(b"refused") };
