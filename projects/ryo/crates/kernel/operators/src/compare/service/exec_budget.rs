//! Per-clause Stage-2 join and residual-bucket complexity budget enforcement.

use super::super::errors::CompareExecError;
use super::super::schema::SubqueryId;

/// Default maximum multi-row bucket candidate probe evaluations allowed per clause execution.
const DEFAULT_MAX_BUCKET_PROBES: usize = 65_536_usize;

/// Default maximum bucket probe evaluations permitted for any single repeated join key in one step.
const DEFAULT_MAX_KEY_BUCKET_PROBES: usize = 8_192_usize;

/// Default maximum surviving intermediate joined row tuples allowed per join step.
const DEFAULT_MAX_INTERMEDIATE_ROWS: usize = 32_768_usize;

/// Explicit per-clause runtime complexity guard preventing degenerate quadratic bucket blowups.
#[derive(Clone, Debug)]
pub(super) struct JoinBudget {
    /// Total O(1) key-only probes (semi-join `KeySet` / `DirectCounts`) performed in this clause.
    key_probes: usize,
    /// Total multi-row bucket candidate probe evaluations consumed so far in this clause.
    bucket_probes: usize,
    /// Maximum permitted multi-row bucket candidate probe evaluations.
    max_probes: usize,
    /// Maximum permitted bucket probes attributable to any single repeated join key.
    max_key_bucket_probes: usize,
    /// Maximum permitted intermediate row tuples materialized by a join step.
    max_intermediate_rows: usize,
    /// Cumulative multi-row bucket probes tracked per `(SubqueryId, bucket_id)`.
    subquery_key_probes: Vec<Vec<usize>>,
}

impl JoinBudget {
    /// Construct a fresh clause execution budget with tightened safety ceilings.
    pub(super) const fn default_budget() -> Self {
        Self {
            key_probes: 0_usize,
            bucket_probes: 0_usize,
            max_probes: DEFAULT_MAX_BUCKET_PROBES,
            max_key_bucket_probes: DEFAULT_MAX_KEY_BUCKET_PROBES,
            max_intermediate_rows: DEFAULT_MAX_INTERMEDIATE_ROWS,
            subquery_key_probes: Vec::new(),
        }
    }

    /// Record one O(1) key-only lookup (key-only semi-join, `KeySet`, or `DirectCounts`).
    #[inline]
    pub(super) fn record_key_probe(&mut self) {
        self.key_probes = self.key_probes.saturating_add(1_usize);
    }

    /// Return the total O(1) key-only probes recorded for this clause.
    #[cfg(test)]
    #[inline]
    pub(super) const fn key_probes(&self) -> usize {
        self.key_probes
    }

    /// Return the total multi-row bucket candidate probes recorded for this clause.
    #[cfg(test)]
    #[inline]
    pub(super) const fn bucket_probes(&self) -> usize {
        self.bucket_probes
    }

    /// Charge one multi-row bucket candidate probe, failing with `CompareExecError::JoinExplosion` if exceeded.
    #[inline]
    pub(super) fn record_probe(&mut self) -> Result<(), CompareExecError> {
        self.bucket_probes = self.bucket_probes.saturating_add(1_usize);
        if self.bucket_probes > self.max_probes {
            return Err(CompareExecError::JoinExplosion);
        }
        Ok(())
    }

    /// Verify that cumulative probes for a single repeated join key stay within the per-key ceiling.
    #[inline]
    pub(super) fn check_key_fanout(&self, key_probes: usize) -> Result<(), CompareExecError> {
        if key_probes > self.max_key_bucket_probes {
            return Err(CompareExecError::JoinExplosion);
        }
        Ok(())
    }

    /// Charge one multi-row bucket probe against `(subquery, bucket_id)`'s per-key fanout budget.
    #[inline]
    pub(super) fn charge_key_bucket(
        &mut self,
        subquery: SubqueryId,
        bucket_id: usize,
    ) -> Result<(), CompareExecError> {
        if self.subquery_key_probes.len() <= subquery.0 {
            self.subquery_key_probes
                .resize_with(subquery.0 + 1_usize, Vec::new);
        }
        let next_count = if let Some(per_bucket) = self.subquery_key_probes.get_mut(subquery.0) {
            if per_bucket.len() <= bucket_id {
                per_bucket.resize(bucket_id + 1_usize, 0_usize);
            }
            per_bucket.get_mut(bucket_id).map_or(0_usize, |count| {
                *count = count.saturating_add(1_usize);
                *count
            })
        } else {
            0_usize
        };
        self.check_key_fanout(next_count)
    }

    /// Verify that an intermediate joined tuple count stays within the bounded row budget.
    #[inline]
    pub(super) fn check_intermediate_rows(&self, count: usize) -> Result<(), CompareExecError> {
        if count > self.max_intermediate_rows {
            return Err(CompareExecError::JoinExplosion);
        }
        Ok(())
    }
}
