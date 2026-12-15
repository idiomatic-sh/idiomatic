//! Capacity limits and measurement names for index construction.

use std::ops::Range;
/// Total four-byte cells retained for reusable row and offset buffers.
pub(super) const IX_CELLS: usize = 1 << 20;
/// Largest sparse map retained for another build.
pub(super) const MAP_CAPACITY: usize = 1 << 12;
/// Maximum number of retained sparse maps.
pub(super) const MAP_COUNT: usize = 64;
/// Upper bound on scratch key and order capacities, and initial sparse reservation.
pub(super) const SCRATCH_CAPACITY: usize = 1 << 16;
/// Small zero-based keys below this bound always qualify for the dense CSR layout.
pub(super) const ZERO_DENSE_MIN: u64 = 16;
/// Zero-based non-null key space may span four times the row count.
pub(super) const ZERO_DENSE_FACTOR: u64 = 4;
/// Hard ceiling on zero-based dense CSR offset-array span (256K entries = 1 MiB max).
pub(super) const ZERO_DENSE_MAX_SPAN: u64 = 1 << 18;
/// Small clustered/nullable key spans below this bound qualify for offset-based dense CSR.
pub(super) const OFFSET_DENSE_MIN: u64 = 16;
/// Clustered/nullable key span may reach twice the row count.
pub(super) const OFFSET_DENSE_FACTOR: u64 = 2;
/// Hard ceiling on clustered/nullable offset CSR span (8K entries = 32 KiB max).
pub(super) const OFFSET_DENSE_MAX_SPAN: u64 = 1 << 13;
/// Minimum retained buffer capacity window accepted unconditionally during buffer reuse.
pub(super) const REUSE_MIN_CAP: usize = 1024;
/// Multiplier in the executor's ordered composite-key hash.
pub(super) const KEY_MULTIPLIER: u64 = 0x517c_c1b7_2722_0a95;
/// A 32-bit row count admits ordinals zero through `u32::MAX - 1`.
pub(super) const SOURCE_ORDINALS: Range<u32> = 0..u32::MAX;
