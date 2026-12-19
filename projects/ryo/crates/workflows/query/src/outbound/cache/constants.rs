//! Constants and closed measuring-vocabulary literals for the `cache` port.

/// Maximum number of request scopes retained in a cache store.
pub(crate) const MAX_KEPT_SCOPES: usize = 8;

/// Byte length of a [`super::types::KeptKey`] digest.
pub(crate) const KEPT_KEY_BYTES: usize = 16;

/// Measuring point recorded around [`super::interface::CacheOutboundPort::read`].
pub(crate) const CACHE_READ_POINT: &[u8] = b"cache.read";

/// Measuring point recorded around reading the on-disk cache file.
pub(crate) const CACHE_READ_IO_POINT: &[u8] = b"cache.read.io";

/// Measuring point recorded around decoding on-disk cache bytes.
pub(crate) const CACHE_READ_DECODE_POINT: &[u8] = b"cache.read.decode";

/// Measuring point recorded around [`super::interface::CacheOutboundPort::keep`].
pub(crate) const CACHE_KEEP_POINT: &[u8] = b"cache.keep";

/// Measuring point recorded around encoding cache bytes for disk persistence.
pub(crate) const CACHE_KEEP_ENCODE_POINT: &[u8] = b"cache.keep.encode";

/// Measuring point recorded around atomic temporary file write, sync, and rename.
pub(crate) const CACHE_KEEP_IO_POINT: &[u8] = b"cache.keep.io";

/// Count name reporting how many scopes were loaded or published.
pub(crate) const CACHE_SCOPES_COUNT: &[u8] = b"scopes";

/// Outcome recorded when a nonempty snapshot was read.
pub(crate) const CACHE_LOADED_OUTCOME: &[u8] = b"loaded";

/// Outcome recorded when a store read answered an empty snapshot.
pub(crate) const CACHE_EMPTY_OUTCOME: &[u8] = b"empty";

/// Outcome recorded when reading the findings file failed and degraded to an empty snapshot.
pub(crate) const CACHE_UNREADABLE_OUTCOME: &[u8] = b"unreadable";

/// Outcome recorded when decoding the findings file failed and degraded to an empty snapshot.
pub(crate) const CACHE_CORRUPT_OUTCOME: &[u8] = b"corrupt";

/// Outcome recorded when updated bytes were persisted.
pub(crate) const CACHE_WRITTEN_OUTCOME: &[u8] = b"written";

/// Outcome recorded when encoded bytes matched the store and no write occurred.
pub(crate) const CACHE_UNCHANGED_OUTCOME: &[u8] = b"unchanged";

/// Outcome recorded when a read or keep returned [`super::errors::CacheError`].
pub(crate) const CACHE_REFUSED_OUTCOME: &[u8] = b"refused";
