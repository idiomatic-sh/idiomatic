//! Arguments and execution kernels of the antijoin operator.
use super::types::{
    AntijoinContext, AntijoinKey, KeyGroup, KeyHash, KeyMatch, KeyPair, LeftKeyEntry, PairKind,
    ProbePolicy, RightKeyEntry, ScanDecision, SelectivityRank,
};
use crate::kernels::concepts::antijoin_kernel::interface::AntijoinKernelServicePort;
use crate::kernels::concepts::band::schema::PairPhase;
use crate::kernels::concepts::composite_probe::interface::CompositeProbeServicePort;
use crate::kernels::concepts::composite_probe::types::CompositeProbeReader;
use crate::kernels::concepts::composite_probe_binding::interface::CompositeProbeBindingServicePort;
use crate::operands::types::{FileDomain, StepInputs};
use crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::column_access::schema::WholeColumns;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort;
use crate::operator_catalog::concepts::paired_columns::schema::DeclaredFieldIndices;
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::row_write::schema::InternalRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use hashbrown::HashTable;
use instrumentation::Instruments as _;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::row_lookup::types::ColumnLookup;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, DirectSlice, IndexState, KeyReach, MatchedRows, RowCount, RowHit, RowNumber,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_read::interface::TableReadServicePort as TableRead;

/// The input steps read by this call, in written order.
fn inputs(arguments: &AntijoinArguments) -> StepInputs {
    StepInputs(vec![arguments.left, arguments.right])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(_: &AntijoinArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(<&Shape>::try_from(InputShapes(shapes))?.clone())
}

/// Priority rank for choosing the primary `right.find` probe column (lower is more selective).
const fn pair_selectivity_rank(kind: PairKind, file_domain: FileDomain) -> SelectivityRank {
    match kind {
        PairKind::Same(CellKind::Node) => SelectivityRank::Node,
        PairKind::FilePair if matches!(file_domain, FileDomain::General) => {
            SelectivityRank::CrossFile
        }
        PairKind::Same(CellKind::Span) => SelectivityRank::Span,
        PairKind::Same(CellKind::Symbol | CellKind::Number) => SelectivityRank::Medium,
        PairKind::Mismatched => SelectivityRank::Mismatched,
        PairKind::Same(CellKind::Flag | CellKind::File) | PairKind::FilePair => {
            SelectivityRank::Low
        }
    }
}

impl CompositeProbeBindingServicePort for CompositeProbeReader<()> {
    type Reader<'a, L, R>
        = CompositeProbeReader<(&'a Self, &'a [L], &'a [R])>
    where
        L: ColumnRead + 'a,
        R: ColumnRead + 'a;
    #[inline]
    fn word_match(&self, left: CellWord, right: CellWord) -> RowHit {
        if left == right {
            RowHit::Hit
        } else {
            RowHit::Miss
        }
    }
}
impl<P: CompositeProbeBindingServicePort, L: ColumnRead, R: ColumnRead> CompositeProbeServicePort
    for CompositeProbeReader<(&P, &[L], &[R])>
{
    #[inline]
    fn key_match(&self, left_row: RowNumber, right_row: RowNumber) -> RowHit {
        let Self((policy, left, right)) = *self;
        let matches =
            |lhs: CellWord, rhs: CellWord| lhs == rhs && policy.word_match(lhs, rhs) == RowHit::Hit;
        let equal = match (left, right) {
            ([l0, l1], [r0, r1]) => {
                matches(l0.at(left_row), r0.at(right_row))
                    && matches(l1.at(left_row), r1.at(right_row))
            }
            ([l0, l1, l2], [r0, r1, r2]) => {
                matches(l0.at(left_row), r0.at(right_row))
                    && matches(l1.at(left_row), r1.at(right_row))
                    && matches(l2.at(left_row), r2.at(right_row))
            }
            _ => {
                left.len() == right.len()
                    && left.iter().zip(right).all(|(left_col, right_col)| {
                        matches(left_col.at(left_row), right_col.at(right_row))
                    })
            }
        };
        if equal { RowHit::Hit } else { RowHit::Miss }
    }

    fn unmatched_against_right(
        self,
        left: RowCount,
        right: RowCount,
        start_row: RowNumber,
    ) -> Result<impl Iterator<Item = RowNumber>, OperatorFault> {
        let Self((policy, lhs, rhs)) = self;
        let left = RowNumbers::try_from(left)?;
        let right = RowNumbers::try_from(right)?;
        let start_idx = usize::try_from(u32::from(start_row)).unwrap_or(left.len());
        let right_keys = P::Reader::from((policy, rhs, rhs));
        let mut table: HashTable<RightKeyEntry> = HashTable::with_capacity(right.len());
        for row in right {
            let hash = KeyHash::from(AntijoinKey(rhs, row));
            let _entry = table
                .entry(
                    hash.0,
                    |entry| {
                        entry.hash == hash && right_keys.key_match(entry.row, row) == RowHit::Hit
                    },
                    |entry| entry.hash.0,
                )
                .or_insert(RightKeyEntry { hash, row });
        }
        Ok(left.skip(start_idx).filter(move |&row| {
            let hash = KeyHash::from(AntijoinKey(lhs, row));
            table
                .find(hash.0, |entry| {
                    entry.hash == hash && self.key_match(row, entry.row) == RowHit::Hit
                })
                .is_none()
        }))
    }

    fn unmatched_left_groups(
        self,
        left: RowCount,
        right: RowCount,
        start_row: RowNumber,
    ) -> Result<impl Iterator<Item = RowNumber>, OperatorFault> {
        let Self((policy, lhs, rhs)) = self;
        let left = RowNumbers::try_from(left)?;
        let right = RowNumbers::try_from(right)?;
        let start_idx = usize::try_from(u32::from(start_row)).unwrap_or(usize::MAX);
        let suffix = left.skip(start_idx);
        let remaining_left = suffix.len();
        let left_keys = P::Reader::from((policy, lhs, lhs));
        let mut table: HashTable<LeftKeyEntry> = HashTable::with_capacity(remaining_left);
        let mut row_groups: Vec<KeyGroup> = Vec::with_capacity(remaining_left);
        let mut distinct_count = 0_u32;
        for row in suffix {
            let hash = KeyHash::from(AntijoinKey(lhs, row));
            let entry = table
                .entry(
                    hash.0,
                    |existing| {
                        existing.hash == hash
                            && left_keys.key_match(existing.row, row) == RowHit::Hit
                    },
                    |existing| existing.hash.0,
                )
                .or_insert_with(|| {
                    let group = KeyGroup(distinct_count);
                    distinct_count = distinct_count.saturating_add(1);
                    LeftKeyEntry { hash, row, group }
                });
            row_groups.push(entry.get().group);
        }
        let group_total =
            usize::try_from(distinct_count).map_err(|_overflow| OperatorFault::ShapeMismatch)?;
        let mut matched = vec![KeyMatch::Unmatched; group_total];
        let mut remaining = group_total;
        for row in right {
            let hash = KeyHash::from(AntijoinKey(rhs, row));
            if let Some(entry) = table.find(hash.0, |existing| {
                existing.hash == hash && self.key_match(existing.row, row) == RowHit::Hit
            }) && let Some(slot) =
                matched.get_mut(usize::try_from(entry.group.0).unwrap_or(usize::MAX))
                && *slot == KeyMatch::Unmatched
            {
                *slot = KeyMatch::Matched;
                remaining = remaining.saturating_sub(1);
                if remaining == 0 {
                    break;
                }
            }
        }
        if remaining == 0 {
            row_groups.clear();
        }
        // The groups correspond exactly to the checked suffix and retain all duplicates.
        Ok((u32::from(start_row)..=u32::MAX)
            .map(RowNumber::from)
            .zip(row_groups)
            .filter_map(move |(number, group)| {
                usize::try_from(group.0)
                    .is_ok_and(|index| matched.get(index) == Some(&KeyMatch::Unmatched))
                    .then_some(number)
            }))
    }
}

/// Stop evaluating a skewed bucket when enough input remains for a hash scan.
const BUCKET_SKEW_LIMIT: usize = 64;
/// A small suffix is cheaper to finish via postings.
const MIN_REMAINING_FOR_FALLBACK: usize = 16;
/// Bound excess candidate checks across otherwise moderate buckets.
const EXTRA_PROBES_LIMIT: usize = 1_024;
/// Maximum right-side row count scanned linearly before building a postings index via `right.find`.
const SMALL_SCAN_RIGHT_LIMIT: usize = 16;

/// Maximum `left_rows * right_rows` product scanned linearly before building a postings index.
const SMALL_SCAN_PRODUCT_LIMIT: usize = 512;

/// Maximum dense node ID eligible for the L1-resident single-column antijoin bitset (`8 KiB` cap).
const DENSE_NODE_BITSET_MAX_ID: u64 = 65_536;

/// Stack-allocated word count for small-file dense node bitsets (`16_384` nodes = `2 KiB`).
const DENSE_NODE_BITSET_STACK_WORDS: usize = 256;

/// Maximum right-side row count unconditionally scanned into a dense node bitset regardless of ratio.
const DENSE_NODE_BITSET_MAX_RIGHT: usize = 4_096;

/// Populate a dense node-ID bitset from a contiguous slice of right-hand `CellKind::Node` words
/// and invoke `probe` with the resulting bitset slice (stack-allocated up to `16_384` nodes).
fn with_dense_node_bitset(
    right_slice: &[CellWord],
    max_id: u64,
    probe: impl FnOnce(&[u64]) -> Result<(), OperatorFault>,
) -> Result<(), OperatorFault> {
    let words_needed = usize::try_from(max_id >> 6_u32)
        .map_err(|_overflow| OperatorFault::ShapeMismatch)?
        .saturating_add(1);
    let mut stack_bits = [0_u64; DENSE_NODE_BITSET_STACK_WORDS];
    let mut heap_bits = Vec::new();
    let bits: &mut [u64] = if words_needed <= DENSE_NODE_BITSET_STACK_WORDS {
        stack_bits
            .get_mut(..words_needed)
            .ok_or(OperatorFault::ShapeMismatch)?
    } else {
        heap_bits.resize(words_needed, 0_u64);
        heap_bits.as_mut_slice()
    };
    for &word in right_slice {
        let raw = usize::try_from(u64::from(word)).unwrap_or(usize::MAX);
        if let Some(slot) = bits.get_mut(raw >> 6_u32) {
            *slot |= 1_u64 << (raw & 63_usize);
        }
    }
    probe(bits)
}

/// Test whether `key` is set in a dense node-ID bitset.
#[inline]
fn dense_node_bitset_contains(bits: &[u64], key: CellWord) -> bool {
    let raw = usize::try_from(u64::from(key)).unwrap_or(usize::MAX);
    bits.get(raw >> 6_u32)
        .is_some_and(|&word| (word & (1_u64 << (raw & 63_usize))) != 0)
}

/// Golden-ratio multiplier for 64-bit Bloom prefiltering during build-left / scan-right antijoin.
const ANTI_BLOOM_MUL: u64 = 0x517c_c1b7_2722_0a95;

/// Compute the 64-bit Bloom bit mask for one key word using its top 6 hash bits.
#[inline]
const fn anti_bloom_bit(raw: u64) -> u64 {
    let shift = raw.wrapping_mul(ANTI_BLOOM_MUL).to_le_bytes()[7] >> 2_u8;
    1_u64 << shift
}

/// Test whether `key` exists in a pre-resolved dense CSR postings slice.
#[inline]
fn dense_lookup_contains(
    base: u64,
    present_buckets: u64,
    null_rows: &[RowNumber],
    offsets: &[RowNumber],
    key: CellWord,
) -> bool {
    let raw = u64::from(key);
    let delta = raw.wrapping_sub(base);
    if delta < present_buckets {
        let slot = usize::try_from(delta).unwrap_or(usize::MAX);
        offsets
            .get(slot..)
            .and_then(|tail| tail.first_chunk::<2>())
            .is_some_and(|&[start, end]| u32::from(start) < u32::from(end))
    } else if raw == u64::MAX {
        !null_rows.is_empty()
    } else {
        false
    }
}

/// Build the left-hand key table and mark every key matched by a right-hand scan.
/// Returns `None` when every distinct left key matched.
fn build_left_unmatched_keys<P, L, R>(
    probes: &P,
    left_rows: RowCount,
    right_rows: RowCount,
    left_col: &L,
    right_col: &R,
) -> Result<Option<FxHashMap<CellWord, KeyMatch>>, OperatorFault>
where
    P: CompositeProbeBindingServicePort,
    L: ColumnRead,
    R: ColumnRead,
{
    let mut keys: FxHashMap<CellWord, KeyMatch> =
        FxHashMap::with_capacity_and_hasher(usize::from(left_rows), FxBuildHasher);
    let mut min_key = u64::MAX;
    let mut max_key = 0_u64;
    let mut bloom = 0_u64;
    for number in RowNumbers::try_from(left_rows)? {
        let key = left_col.at(number);
        let raw = u64::from(key);
        min_key = min_key.min(raw);
        max_key = max_key.max(raw);
        bloom |= anti_bloom_bit(raw);
        let _entry = keys.entry(key).or_insert(KeyMatch::Unmatched);
    }
    let mut remaining = keys.len();
    if let DirectSlice::Contiguous(raw_right) = right_col.direct_slice() {
        let right_slice = raw_right
            .get(..usize::from(right_rows))
            .unwrap_or(raw_right);
        for &key in right_slice {
            let raw = u64::from(key);
            if raw < min_key || raw > max_key || (bloom & anti_bloom_bit(raw)) == 0 {
                continue;
            }
            if let Some(slot) = keys.get_mut(&key)
                && *slot == KeyMatch::Unmatched
                && probes.word_match(key, key) == RowHit::Hit
            {
                *slot = KeyMatch::Matched;
                remaining = remaining.saturating_sub(1);
                if remaining == 0 {
                    return Ok(None);
                }
            }
        }
        return Ok(Some(keys));
    }
    for right_row in RowNumbers::try_from(right_rows)? {
        let key = right_col.at(right_row);
        let raw = u64::from(key);
        if raw < min_key || raw > max_key || (bloom & anti_bloom_bit(raw)) == 0 {
            continue;
        }
        if let Some(slot) = keys.get_mut(&key)
            && *slot == KeyMatch::Unmatched
            && probes.word_match(key, key) == RowHit::Hit
        {
            *slot = KeyMatch::Matched;
            remaining = remaining.saturating_sub(1);
            if remaining == 0 {
                return Ok(None);
            }
        }
    }
    Ok(Some(keys))
}

/// Minimum `EveryPiece` cross-file right-side row count required to flip to build-left / scan-right.
const ASYMMETRIC_SCAN_MIN_RIGHT: usize = 4_096;

/// Minimum unindexed single-file right-side row count eligible to flip to build-left / scan-right.
const SINGLE_FILE_SCAN_MIN_RIGHT: usize = 512;

/// Maximum left-side row count eligible for single-file build-left / scan-right.
const SINGLE_FILE_SCAN_MAX_LEFT: usize = 256;

/// Decide whether to flip an asymmetric antijoin to build-left / scan-right.
fn scan_decision(
    policy: ProbePolicy,
    left_rows: RowCount,
    right_rows: RowCount,
    right_index_state: IndexState,
) -> ScanDecision {
    let (left_len, right_len) = (usize::from(left_rows), usize::from(right_rows));
    let flip = match policy.phase {
        PairPhase::CrossFile => {
            policy.reach == KeyReach::EveryPiece
                && right_len >= ASYMMETRIC_SCAN_MIN_RIGHT
                && left_len.saturating_mul(4) < right_len
        }
        PairPhase::SingleFile | PairPhase::SingleFileClean => {
            right_index_state == IndexState::Unindexed
                && right_len >= SINGLE_FILE_SCAN_MIN_RIGHT
                && left_len <= SINGLE_FILE_SCAN_MAX_LEFT
                && left_len.saturating_mul(8) < right_len
        }
    };
    if flip {
        ScanDecision::BuildLeftScanRight
    } else {
        ScanDecision::ProbeRight
    }
}

/// Classify, elide redundant single-file `File` pairs, and place the most selective key pair first.
fn order_key_pairs(
    left_ords: Vec<ColumnNumber>,
    right_ords: Vec<ColumnNumber>,
    left_shape: &Shape,
    right_shape: &Shape,
    ctx: AntijoinContext<'_>,
) -> Vec<KeyPair> {
    let (left_cols, right_cols) = (left_shape.as_ref(), right_shape.as_ref());
    let mut pairs: Vec<KeyPair> = left_ords
        .into_iter()
        .zip(right_ords)
        .enumerate()
        .map(|(idx, (lo, ro))| {
            let lk = left_cols
                .get(usize::try_from(u32::from(lo)).unwrap_or(usize::MAX))
                .map(|col| col.kind);
            let rk = right_cols
                .get(usize::try_from(u32::from(ro)).unwrap_or(usize::MAX))
                .map(|col| col.kind);
            let kind = match (lk, rk) {
                (Some(CellKind::File), Some(CellKind::File)) => PairKind::FilePair,
                (Some(l_kind), Some(r_kind)) if l_kind == r_kind => PairKind::Same(l_kind),
                _ => PairKind::Mismatched,
            };
            let reach = ctx
                .right_reaches
                .get(idx)
                .copied()
                .unwrap_or(KeyReach::EveryPiece);
            KeyPair {
                left: lo,
                right: ro,
                kind,
                reach,
            }
        })
        .collect();
    if ctx.file_domain == FileDomain::SingleFileClean
        && pairs.len() >= 2
        && pairs.iter().any(|pair| pair.kind != PairKind::FilePair)
    {
        pairs.retain(|pair| pair.kind != PairKind::FilePair);
    }
    if let Some((best_idx, _)) = pairs
        .iter()
        .enumerate()
        .min_by_key(|(_, pair)| pair_selectivity_rank(pair.kind, ctx.file_domain))
        && best_idx != 0
    {
        pairs.swap(0, best_idx);
    }
    pairs
}

/// Emit all left rows absent from `right` using a pre-resolved [`ColumnLookup`].
fn emit_unmatched_single<P, L, R, W, K, C>(
    probes: &P,
    left_rows: RowCount,
    left_col: &L,
    right: &R,
    right_ord: ColumnNumber,
    output_columns: &WholeColumns<K, C>,
    writer: &mut W,
) -> Result<(), OperatorFault>
where
    P: CompositeProbeBindingServicePort,
    L: ColumnRead,
    R: TableRead,
    W: RowWriteServicePort,
    K: ExactSizeIterator<Item = CellKind> + Clone,
    C: ColumnRead,
{
    match right.column_lookup(right_ord) {
        ColumnLookup::Dense {
            base,
            present_buckets,
            null_rows,
            offsets,
            ..
        } => {
            for number in RowNumbers::try_from(left_rows)? {
                let key = left_col.at(number);
                if !dense_lookup_contains(base, present_buckets, null_rows, offsets, key)
                    || probes.word_match(key, key) == RowHit::Miss
                {
                    writer.project_row(InternalRow::from((output_columns, number)).0);
                }
            }
        }
        ColumnLookup::Sparse(index) => {
            for number in RowNumbers::try_from(left_rows)? {
                let key = left_col.at(number);
                if MatchedRows::from((index, key)).0.is_empty()
                    || probes.word_match(key, key) == RowHit::Miss
                {
                    writer.project_row(InternalRow::from((output_columns, number)).0);
                }
            }
        }
        ColumnLookup::Unavailable => {
            for number in RowNumbers::try_from(left_rows)? {
                let key = left_col.at(number);
                if probes.word_match(key, key) == RowHit::Miss
                    || right.find(right_ord, key).next().is_none()
                {
                    writer.project_row(InternalRow::from((output_columns, number)).0);
                }
            }
        }
    }
    Ok(())
}

/// Inputs bundled for [`probe_multiple_indexed`] to stay within Clippy's argument limit.
struct MultiProbeInput<'a, P, L, R, K, C> {
    /// Composite key word matcher.
    probes: &'a P,
    /// Number of left-hand rows to probe.
    left_rows: RowCount,
    /// Right-hand table reader.
    right: &'a R,
    /// Primary left-hand key cursor.
    primary_left: &'a L,
    /// Primary right-hand key column ordinal.
    primary_right: ColumnNumber,
    /// Output columns copied for surviving left rows.
    output_columns: &'a WholeColumns<K, C>,
}

/// Probe a composite-key antijoin via primary postings until complete or skew triggers fallback.
fn probe_multiple_indexed<P, L, R, W, K, C, M>(
    input: &MultiProbeInput<'_, P, L, R, K, C>,
    remaining_match: M,
    writer: &mut W,
) -> Result<Option<RowNumber>, OperatorFault>
where
    P: CompositeProbeBindingServicePort,
    L: ColumnRead,
    R: TableRead,
    W: RowWriteServicePort,
    K: ExactSizeIterator<Item = CellKind> + Clone,
    C: ColumnRead,
    M: Fn(RowNumber, RowNumber) -> RowHit,
{
    let &MultiProbeInput {
        probes,
        left_rows,
        right,
        primary_left,
        primary_right,
        output_columns,
    } = input;
    let left_len = usize::from(left_rows);
    let primary_lookup = right.column_lookup(primary_right);
    let mut checked = 0_usize;
    let mut extra_probes = 0_usize;
    for (idx, number) in RowNumbers::try_from(left_rows)?.enumerate() {
        let remaining_left = left_len.saturating_sub(idx);
        let mut bucket_visits = 0_usize;
        let mut skewed = false;
        let primary = primary_left.at(number);
        let mut check_right = |right_row| {
            bucket_visits += 1;
            if remaining_match(number, right_row) == RowHit::Hit {
                true
            } else if bucket_visits > BUCKET_SKEW_LIMIT
                && remaining_left > MIN_REMAINING_FOR_FALLBACK
            {
                skewed = true;
                true
            } else {
                false
            }
        };
        let hit = probes.word_match(primary, primary) == RowHit::Hit
            && match primary_lookup {
                ColumnLookup::Unavailable => {
                    right.find(primary_right, primary).any(&mut check_right)
                }
                lookup @ (ColumnLookup::Dense { .. } | ColumnLookup::Sparse(_)) => {
                    MatchedRows::from((lookup, primary))
                        .0
                        .iter()
                        .copied()
                        .any(&mut check_right)
                }
            };
        if skewed {
            return Ok(Some(number));
        }
        if !hit {
            writer.project_row(InternalRow::from((output_columns, number)).0);
        }
        checked += 1;
        extra_probes = extra_probes.saturating_add(bucket_visits.saturating_sub(1));
        if extra_probes > EXTRA_PROBES_LIMIT
            && extra_probes > checked.saturating_mul(4)
            && remaining_left.saturating_sub(1) > 32
        {
            return Ok(Some(RowNumber::from(u32::from(number).saturating_add(1))));
        }
    }
    Ok(None)
}

item!(AntijoinItem, Antijoin, AntijoinArguments);

impl<'scan, Session> AntijoinKernelServicePort for Session
where
    Session: PairedColumnsServicePort<'scan, 0>,
    Session::Right: TableRead,
{
    type Arguments = AntijoinArguments;
    /// Exclude a left row when the right-hand store finds its complete key, honoring cross-file
    /// `KeyReach` metadata to flip asymmetric `EveryPiece` probes to build-left / stream-scan-right.
    fn antijoin(
        &mut self,
        arguments: &AntijoinArguments,
        shapes: AntijoinShapes<'_>,
        ctx: AntijoinContext<'_>,
    ) -> Result<(), OperatorFault> {
        self.recorder().measure(
            concat!(module_path!(), stringify!(::run_with_context)).into(),
            || {
                let probes = self.probes();
                let (left, right, _, writer) = self.active_pair();
                if arguments.left_on.len() != arguments.right_on.len() {
                    return Err(OperatorFault::ShapeMismatch);
                }
                let left_ords = Vec::from(DeclaredFieldIndices::try_from((
                    shapes.left,
                    arguments.left_on.as_slice(),
                ))?);
                let right_ords = Vec::from(DeclaredFieldIndices::try_from((
                    shapes.right,
                    arguments.right_on.as_slice(),
                ))?);
                if usize::from(left.rows()) == 0 {
                    return Ok(());
                }
                if usize::from(right.rows()) == 0 {
                    let output_columns = left.all_columns()?;
                    for number in RowNumbers::try_from(left.rows())? {
                        RowWriteServicePort::project_row(
                            writer,
                            InternalRow::from((&output_columns, number)).0,
                        );
                    }
                    return Ok(());
                }
                if let ([left_ord], [right_ord]) = (left_ords.as_slice(), right_ords.as_slice()) {
                    let lk = shapes
                        .left
                        .as_ref()
                        .get(usize::try_from(u32::from(*left_ord)).unwrap_or(usize::MAX))
                        .map(|col| col.kind);
                    let rk = shapes
                        .right
                        .as_ref()
                        .get(usize::try_from(u32::from(*right_ord)).unwrap_or(usize::MAX))
                        .map(|col| col.kind);
                    let kind = match (lk, rk) {
                        (Some(CellKind::File), Some(CellKind::File)) => PairKind::FilePair,
                        (Some(l_kind), Some(r_kind)) if l_kind == r_kind => PairKind::Same(l_kind),
                        _ => PairKind::Mismatched,
                    };
                    let policy = ProbePolicy {
                        kind,
                        reach: ctx
                            .right_reaches
                            .first()
                            .copied()
                            .unwrap_or(KeyReach::EveryPiece),
                        phase: ctx.phase,
                    };
                    return self.probe_single(*left_ord, *right_ord, policy);
                }
                // A clean file has one constant file word on both sides. It is redundant
                // only if the selected policy permits that word to match itself.
                let mut ordering = ctx;
                if ctx.file_domain == FileDomain::SingleFileClean
                    && left_ords
                        .iter()
                        .find(|&&ord| left.kind(ord) == CellKind::File)
                        .is_some_and(|&file| {
                            let word = left.column(file).at(0.into());
                            probes.word_match(word, word) == RowHit::Miss
                        })
                {
                    ordering.file_domain = FileDomain::General;
                }
                let pairs =
                    order_key_pairs(left_ords, right_ords, shapes.left, shapes.right, ordering);
                let policy = ProbePolicy {
                    kind: pairs.first().map_or(PairKind::Mismatched, |pair| pair.kind),
                    reach: pairs
                        .first()
                        .map_or(KeyReach::EveryPiece, |pair| pair.reach),
                    phase: ctx.phase,
                };
                let (ordered_left, ordered_right): (Vec<_>, Vec<_>) = pairs
                    .into_iter()
                    .map(|pair| (pair.left, pair.right))
                    .unzip();
                match (ordered_left.as_slice(), ordered_right.as_slice()) {
                    // Even when every key was elided the source width must still be addressable.
                    ([], []) => left.all_columns().map(drop),
                    ([left_col], [right_col]) => self.probe_single(*left_col, *right_col, policy),
                    _ => self.probe_multiple(&ordered_left, &ordered_right, policy),
                }
            },
        )
    }
    /// Probe one key through a tiny scan, reversed hash lookup or the right-hand index.
    fn probe_single(
        &mut self,
        left_ord: ColumnNumber,
        right_ord: ColumnNumber,
        policy: ProbePolicy,
    ) -> Result<(), OperatorFault> {
        let probes = self.probes();
        let (left, right, _, writer) = self.active_pair();

        let output_columns = left.all_columns()?;
        let left_col = left.column(left_ord);
        let (left_len, right_len) = (usize::from(left.rows()), usize::from(right.rows()));
        if right_len <= SMALL_SCAN_RIGHT_LIMIT
            || left_len.saturating_mul(right_len) <= SMALL_SCAN_PRODUCT_LIMIT
        {
            let right_col = right.column(right_ord);
            let mut tiny = [CellWord::from(u64::MAX); SMALL_SCAN_RIGHT_LIMIT];
            let contiguous = match right_col.direct_slice() {
                DirectSlice::Contiguous(slice) => Some(slice.get(..right_len).unwrap_or(slice)),
                DirectSlice::Translated if policy.phase == PairPhase::CrossFile => {
                    if right_len > SMALL_SCAN_RIGHT_LIMIT {
                        for number in RowNumbers::try_from(left.rows())? {
                            let key = left_col.at(number);
                            if probes.word_match(key, key) == RowHit::Miss
                                || !RowNumbers::try_from(right.rows())?
                                    .any(|row| right_col.at(row) == key)
                            {
                                RowWriteServicePort::project_row(
                                    writer,
                                    InternalRow::from((&output_columns, number)).0,
                                );
                            }
                        }
                        return Ok(());
                    }
                    for (slot, row) in tiny.iter_mut().zip(RowNumbers::try_from(right.rows())?) {
                        *slot = right_col.at(row);
                    }
                    tiny.get(..right_len)
                }
                DirectSlice::Translated => None,
            };
            if let Some(slice) = contiguous {
                for number in RowNumbers::try_from(left.rows())? {
                    let key = left_col.at(number);
                    if probes.word_match(key, key) == RowHit::Miss || !slice.contains(&key) {
                        writer.project_row(InternalRow::from((&output_columns, number)).0);
                    }
                }
                return Ok(());
            }
        }
        if policy.kind == PairKind::Same(CellKind::Node)
            && (right_len <= DENSE_NODE_BITSET_MAX_RIGHT || left_len.saturating_mul(8) >= right_len)
        {
            let right_col = right.column(right_ord);
            if let DirectSlice::Contiguous(raw_right) = right_col.direct_slice() {
                let right_slice = raw_right.get(..right_len).unwrap_or(raw_right);
                if let Some(max_id) = right_slice.iter().map(|&word| u64::from(word)).max()
                    && max_id < DENSE_NODE_BITSET_MAX_ID
                {
                    return with_dense_node_bitset(right_slice, max_id, |bits| {
                        for number in RowNumbers::try_from(left.rows())? {
                            let key = left_col.at(number);
                            if !dense_node_bitset_contains(bits, key)
                                || probes.word_match(key, key) == RowHit::Miss
                            {
                                writer.project_row(InternalRow::from((&output_columns, number)).0);
                            }
                        }
                        Ok(())
                    });
                }
            }
        }
        if scan_decision(
            policy,
            left.rows(),
            right.rows(),
            right.index_state(right_ord),
        ) == ScanDecision::BuildLeftScanRight
        {
            let right_col = right.column(right_ord);
            if let Some(keys) =
                build_left_unmatched_keys(probes, left.rows(), right.rows(), &left_col, &right_col)?
            {
                for number in RowNumbers::try_from(left.rows())?
                    .filter(|&number| keys.get(&left_col.at(number)) == Some(&KeyMatch::Unmatched))
                {
                    writer.project_row(InternalRow::from((&output_columns, number)).0);
                }
            }
            return Ok(());
        }
        emit_unmatched_single(
            probes,
            left.rows(),
            &left_col,
            right,
            right_ord,
            &output_columns,
            writer,
        )
    }
    /// Probe all keys in selectivity order, switching to a composite hash for skewed runs.
    fn probe_multiple(
        &mut self,
        ordered_left: &[ColumnNumber],
        ordered_right: &[ColumnNumber],
        policy: ProbePolicy,
    ) -> Result<(), OperatorFault> {
        let probes = self.probes();
        let (left, right, _, writer) = self.active_pair();

        let output_columns = left.all_columns()?;
        let lhs = left.cursors(ordered_left);
        let (left_len, right_len) = (usize::from(left.rows()), usize::from(right.rows()));
        let rhs = right.cursors(ordered_right);
        let (lhs, rhs) = (lhs.as_slice(), rhs.as_slice());
        let probe =
            <Session::Probes as CompositeProbeBindingServicePort>::Reader::from((probes, lhs, rhs));
        if (right_len <= SMALL_SCAN_RIGHT_LIMIT
            || left_len.saturating_mul(right_len) <= SMALL_SCAN_PRODUCT_LIMIT)
            && (policy.phase == PairPhase::CrossFile
                || rhs
                    .iter()
                    .all(|col| matches!(col.direct_slice(), DirectSlice::Contiguous(_))))
        {
            for number in RowNumbers::try_from(left.rows())? {
                let matched = RowNumbers::try_from(right.rows())?
                    .any(|row| probe.key_match(number, row) == RowHit::Hit);
                if !matched {
                    writer.project_row(InternalRow::from((&output_columns, number)).0);
                }
            }
            return Ok(());
        }
        let low_card_primary = matches!(policy.kind, PairKind::Same(CellKind::Flag));
        let primary_index_state = ordered_right
            .first()
            .map_or(IndexState::Indexed, |&col| right.index_state(col));
        let start_row = if scan_decision(policy, left.rows(), right.rows(), primary_index_state)
            == ScanDecision::BuildLeftScanRight
            || (low_card_primary && left_len > 32 && right_len > 32)
        {
            0_u32.into()
        } else {
            let (Some(primary_left), Some(&primary_right), Some(rest_left), Some(rest_right)) = (
                lhs.first(),
                ordered_right.first(),
                lhs.get(1..),
                rhs.get(1..),
            ) else {
                return Ok(());
            };
            let remaining_keys =
                <Session::Probes as CompositeProbeBindingServicePort>::Reader::from((
                    probes, rest_left, rest_right,
                ));
            let Some(start) = probe_multiple_indexed(
                &MultiProbeInput {
                    probes,
                    left_rows: left.rows(),
                    right,
                    primary_left,
                    primary_right,
                    output_columns: &output_columns,
                },
                |left_row, right_row| remaining_keys.key_match(left_row, right_row),
                writer,
            )?
            else {
                return Ok(());
            };
            start
        };
        let start_idx = usize::try_from(u32::from(start_row)).unwrap_or(left_len);
        if right_len <= left_len.saturating_sub(start_idx) {
            for number in probe.unmatched_against_right(left.rows(), right.rows(), start_row)? {
                writer.project_row(InternalRow::from((&output_columns, number)).0);
            }
        } else {
            for number in probe.unmatched_left_groups(left.rows(), right.rows(), start_row)? {
                writer.project_row(InternalRow::from((&output_columns, number)).0);
            }
        }
        Ok(())
    }
}
