//! `sysinfo`-backed implementation of [`MemoryOutboundPort`].

#[cfg(target_os = "linux")]
use super::constants::PROC_SELF;
use super::constants::{PROCESS_MISSING_MESSAGE, REFRESH_EMPTY_MESSAGE};
use crate::outbound::memory::constants::BASIS_POINTS_FULL;
use crate::outbound::memory::errors::MemoryError;
use crate::outbound::memory::interface::MemoryOutboundPort;
use crate::outbound::memory::types::{
    MemoryBudget, MemoryBytes, MemoryFailure, MemoryOutcome, MemoryPoint,
};
use instrumentation::Instruments;
#[cfg(target_os = "linux")]
use sysinfo::Pid;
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
            let computed = MemoryBytes::from(u64::try_from(scaled).unwrap_or(u64::MAX));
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
        // sysinfo reads /proc/<pid>. The mount can belong to a parent PID
        // namespace, where getpid() may even identify an unrelated process.
        #[cfg(target_os = "linux")]
        let current = std::fs::read_link(PROC_SELF)
            .map_err(|err| MemoryFailure::from(err.to_string()))
            .and_then(|target| {
                target
                    .to_string_lossy()
                    .parse::<Pid>()
                    .map_err(|err| MemoryFailure::from(err.to_string()))
            });
        #[cfg(not(target_os = "linux"))]
        let current = sysinfo::get_current_pid().map_err(|err| MemoryFailure::from(err.to_owned()));
        let result = match current {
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
            Err(reason) => Err(MemoryError::Unreadable { reason }),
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
