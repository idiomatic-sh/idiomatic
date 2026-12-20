//! Queue split-rule outcomes without materializing every empty crossing.
use super::interface::OutcomesServicePort;
use super::types::{CutCarry, FrontierScope, QueuedFrontier, QueuedFrontierKind, QueuedFrontiers};
use crate::completeness::types::RulePartials;
use crate::file_visit::types::GroupKey;
use crate::scan::errors::FileRefusal;
use crate::scan::types::ScanPoint;
use crate::scan::types::{EnabledRule, RuleCount, ScanCounters};
use instrumentation::Instruments;

/// Reports cross-file handovers to the selected recorder.
#[derive(Debug)]
pub(super) struct OutcomesService<I> {
    /// Recorder shared by this worker.
    instruments: I,
}

impl<I: Instruments> OutcomesService<I> {
    /// Bind the recorder once for all files.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> OutcomesServicePort for OutcomesService<I> {
    fn witness_empty_request(&self, enabled: &EnabledRule, queued_frontiers: &mut QueuedFrontiers) {
        if queued_frontiers
            .0
            .iter()
            .any(|queued| queued.request == enabled.request)
        {
            return;
        }
        queued_frontiers.0.push(QueuedFrontier {
            binding: enabled.binding,
            request: enabled.request,
            group: FrontierScope::Unscoped,
            kind: QueuedFrontierKind::Empty {
                partial: Vec::new(),
            },
        });
    }

    fn finish_cut_rule_frontier(
        &self,
        enabled: &EnabledRule,
        group: GroupKey,
        carry: CutCarry,
        partials: RulePartials,
        queued: &mut QueuedFrontiers,
        counters: &mut ScanCounters,
    ) -> Result<RulePartials, FileRefusal> {
        let start = self.instruments.enter(ScanPoint::RuleFrontier.into());
        let (kind, answer) = match carry {
            CutCarry::Refused(refusal) => {
                counters.refused =
                    RuleCount::from(u64::from(counters.refused).saturating_add(1_u64));
                (
                    Some(QueuedFrontierKind::Refused(refusal.clone())),
                    Err(refusal),
                )
            }
            CutCarry::Rows(inputs) => {
                counters.productive =
                    RuleCount::from(u64::from(counters.productive).saturating_add(1_u64));
                (
                    Some(QueuedFrontierKind::Rows {
                        inputs,
                        partial: partials.0.clone(),
                    }),
                    Ok(partials),
                )
            }
            CutCarry::Empty => {
                counters.empty = RuleCount::from(u64::from(counters.empty).saturating_add(1_u64));
                if partials.0.is_empty() {
                    self.witness_empty_request(enabled, queued);
                    (None, Ok(partials))
                } else {
                    (
                        Some(QueuedFrontierKind::Empty {
                            partial: partials.0.clone(),
                        }),
                        Ok(partials),
                    )
                }
            }
        };
        if let Some(kind) = kind {
            queued.0.push(QueuedFrontier {
                binding: enabled.binding,
                request: enabled.request,
                group: FrontierScope::Group(group),
                kind,
            });
        }
        self.instruments.leave(start, &[]);
        answer
    }
}
