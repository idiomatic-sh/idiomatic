//! `sysinfo`-backed implementation of [`MemoryOutboundPort`].

use super::constants::{PROCESS_MISSING_MESSAGE, REFRESH_EMPTY_MESSAGE};
use crate::outbound::memory::constants::BASIS_POINTS_FULL;
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::{
    MemoryBudget, MemoryBytes, MemoryFailure, MemoryOutcome, MemoryPoint,
};
use instrumentation::Instruments;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

/// Memory adapter reading host totals and process resident bytes via `sysinfo::System`.
#[derive(Debug)]
pub(super) struct MemorySysinfoAdapter<I> {
    /// Budget policy configured once at the edge.
    asked: MemoryBudget,
    /// Measuring kit injected at construction.
    instruments: I,
}

impl<I> MemorySysinfoAdapter<I> {
    /// Builds a `sysinfo` memory adapter held to `asked` with measuring `instruments`.
    #[must_use = "use the constructed sysinfo memory adapter as a MemoryOutboundPort"]
    pub(super) const fn new(asked: MemoryBudget, instruments: I) -> Self {
        Self { asked, instruments }
    }
}

/// Resolves `asked` against observed `(available, total)` host memory byte counts.
fn resolve_budget(
    asked: MemoryBudget,
    available: MemoryBytes,
    total: MemoryBytes,
) -> Result<MemoryBytes, MemoryError> {
    match asked {
        MemoryBudget::Unbounded => Ok(MemoryBytes::from(u64::MAX)),
        MemoryBudget::Machine => {
            if u64::from(available) == 0_u64 {
                Err(MemoryError::NoneAvailable)
            } else {
                Ok(available)
            }
        }
        MemoryBudget::Bytes(requested) => {
            if u64::from(available) == 0_u64 {
                Err(MemoryError::NoneAvailable)
            } else if requested > available {
                Err(MemoryError::MoreThanAvailable {
                    asked: requested,
                    available,
                })
            } else {
                Ok(requested)
            }
        }
        MemoryBudget::FractionOfTotal(basis_points) => {
            let total_bytes = u64::from(total);
            if total_bytes == 0_u64 || u64::from(available) == 0_u64 {
                return Err(MemoryError::NoneAvailable);
            }
            let bps = u16::from(basis_points);
            let scaled = u128::from(total_bytes).saturating_mul(u128::from(bps))
                / u128::from(BASIS_POINTS_FULL);
            let Ok(bytes) = u64::try_from(scaled) else {
                return Err(MemoryError::MoreThanAvailable {
                    asked: MemoryBytes::from(u64::MAX),
                    available: total,
                });
            };
            let computed = MemoryBytes::from(bytes);
            if bps > BASIS_POINTS_FULL {
                return Err(MemoryError::MoreThanAvailable {
                    asked: computed,
                    available: total,
                });
            }
            Ok(computed.min(available))
        }
    }
}

/// Test-only access to the pure budget-resolution calculation.
#[cfg(test)]
pub(super) fn resolve_budget_for_test(
    asked: MemoryBudget,
    available: MemoryBytes,
    total: MemoryBytes,
) -> Result<MemoryBytes, MemoryError> {
    resolve_budget(asked, available, total)
}

/// Maps a [`MemoryError`] to its closed [`MemoryOutcome`] label.
const fn error_outcome(error: &MemoryError) -> MemoryOutcome {
    match error {
        MemoryError::Unreadable { .. } => MemoryOutcome::Unreadable,
        MemoryError::NoneAvailable => MemoryOutcome::NoneAvailable,
        MemoryError::MoreThanAvailable { .. } => MemoryOutcome::MoreThanAvailable,
    }
}

impl<I: Instruments> MemoryOutboundPort for MemorySysinfoAdapter<I> {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        let start = self.instruments.enter(MemoryPoint::Budget.into());
        let result = if self.asked == MemoryBudget::Unbounded {
            Ok(MemoryBytes::from(u64::MAX))
        } else {
            let mut system = System::new();
            system.refresh_memory();
            let mut available = system.available_memory();
            let mut total = system.total_memory();
            if let Some(limits) = system.cgroup_limits()
                && limits.total_memory > 0_u64
            {
                total = total.min(limits.total_memory);
                available = available.min(limits.free_memory);
            }
            resolve_budget(
                self.asked,
                MemoryBytes::from(available),
                MemoryBytes::from(total),
            )
        };
        let outcome = match &result {
            Ok(_) => MemoryOutcome::Ok,
            Err(error) => error_outcome(error),
        };
        self.instruments
            .outcome(MemoryPoint::Budget.into(), outcome.into());
        self.instruments.leave(start, &[]);
        result
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        let start = self.instruments.enter(MemoryPoint::ResidentBytes.into());
        let result = match sysinfo::get_current_pid() {
            Ok(pid) => {
                let mut system = System::new();
                let refreshed = system.refresh_processes_specifics(
                    ProcessesToUpdate::Some(&[pid]),
                    true,
                    ProcessRefreshKind::nothing().with_memory(),
                );
                if refreshed == 0_usize {
                    Err(MemoryError::Unreadable {
                        reason: MemoryFailure::from(String::from(REFRESH_EMPTY_MESSAGE)),
                    })
                } else {
                    match system.process(pid) {
                        Some(process) => Ok(MemoryBytes::from(process.memory())),
                        None => Err(MemoryError::Unreadable {
                            reason: MemoryFailure::from(String::from(PROCESS_MISSING_MESSAGE)),
                        }),
                    }
                }
            }
            Err(reason) => Err(MemoryError::Unreadable {
                reason: MemoryFailure::from(reason.to_owned()),
            }),
        };
        let outcome = match &result {
            Ok(_) => MemoryOutcome::Ok,
            Err(error) => error_outcome(error),
        };
        self.instruments
            .outcome(MemoryPoint::ResidentBytes.into(), outcome.into());
        self.instruments.leave(start, &[]);
        result
    }
}
