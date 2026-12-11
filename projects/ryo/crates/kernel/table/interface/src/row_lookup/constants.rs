//! Capacity limits and measurement names for index construction.

/// Total four-byte cells retained for reusable row and offset buffers.
pub(super) const IX_CELLS: usize = 1 << 20;
/// Largest sparse map retained for another build.
pub(super) const MAP_CAPACITY: usize = 1 << 12;
/// Maximum number of retained sparse maps.
pub(super) const MAP_COUNT: usize = 64;
/// Upper bound on scratch key and order capacities, and initial sparse reservation.
pub(super) const SCRATCH_CAPACITY: usize = 1 << 16;
/// Small key spans below this bound always qualify for the dense CSR layout.
pub(super) const DENSE_MIN: u64 = 1024;
/// Dense key span may reach four times the row count.
pub(super) const DENSE_FACTOR: u64 = 4;
/// Hard ceiling on dense CSR offset-array span (4M entries = 16 MiB max).
pub(super) const DENSE_MAX_SPAN: u64 = 1 << 22;
/// Multiplier in the executor's ordered composite-key hash.
pub(super) const KEY_MULTIPLIER: u64 = 0x517c_c1b7_2722_0a95;
/// A 32-bit row count admits ordinals zero through `u32::MAX - 1`.
pub(super) const SOURCE_ORDINALS: std::ops::Range<u32> = 0..u32::MAX;
