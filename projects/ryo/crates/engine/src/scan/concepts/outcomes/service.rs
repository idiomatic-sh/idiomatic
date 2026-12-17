//! Queue split-rule outcomes without materializing every empty crossing.
use super::interface::OutcomesServicePort;
use super::types::QueuedFrontierKind;
use super::types::{CutCarry, QueuedFrontier};
use crate::file_visit::types::GroupKey;
use crate::scan::errors::FileRefusal;
use crate::scan::types::ScanPoint;
use crate::scan::types::{EnabledRule, PartialRead, ScanCounters};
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
    fn witness_empty_request(
        &self,
        enabled: &EnabledRule,
        queued_frontiers: &mut Vec<QueuedFrontier>,
    ) {
        if queued_frontiers
            .iter()
            .any(|queued| queued.request == enabled.request)
        {
            return;
        }
        queued_frontiers.push(QueuedFrontier {
            binding: enabled.binding,
            request: enabled.request,
            group: None,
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
        partials: Vec<PartialRead>,
        queued: &mut Vec<QueuedFrontier>,
        counters: &mut ScanCounters,
    ) -> Result<Vec<PartialRead>, FileRefusal> {
        let start = self.instruments.enter(ScanPoint::RuleFrontier.into());
        let (kind, answer) = match carry {
            CutCarry::Refused(refusal) => {
                counters.refused.increment();
                (
                    Some(QueuedFrontierKind::Refused(refusal.clone())),
                    Err(refusal),
                )
            }
            CutCarry::Rows(inputs) => {
                counters.productive.increment();
                (
                    Some(QueuedFrontierKind::Rows {
                        inputs,
                        partial: partials.clone(),
                    }),
                    Ok(partials),
                )
            }
            CutCarry::Empty => {
                counters.empty.increment();
                if partials.is_empty() {
                    self.witness_empty_request(enabled, queued);
                    (None, Ok(partials))
                } else {
                    (
                        Some(QueuedFrontierKind::Empty {
                            partial: partials.clone(),
                        }),
                        Ok(partials),
                    )
                }
            }
        };
        if let Some(kind) = kind {
            queued.push(QueuedFrontier {
                binding: enabled.binding,
                request: enabled.request,
                group: Some(group),
                kind,
            });
        }
        self.instruments.leave(start, &[]);
        answer
    }
}
