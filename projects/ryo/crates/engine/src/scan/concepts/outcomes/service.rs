//! Construction and inspection helpers for [`crate::scan::types::PartialRelation`],
//! [`crate::scan::types::PartialRead`], and [`crate::scan::types::FileAnswers`].
use crate::scan::types::FileAnswers;
use crate::scan::types::PartialRead;
use crate::scan::types::PartialRelation;
use crate::scan::types::RuleAnswer;
use crate::scan::types::RuleCount;
use crate::scan::types::{CarriedInput};
use crate::scan::concepts::file_visit::types::GroupKey;
use crate::scan::concepts::rule_dispatch::types::{
    QueuedFrontier, QueuedFrontierKind, RuleOutputs,
};
use crate::scan::errors::{FileRefusal, PartialCause};
use crate::scan::types::{EnabledRule, ScanPoint};
use instrumentation::Instruments;
use ryo_relations::catalog::types::Relation;
use ryo_relations::description::types::RelationName;
use ryo_relations::row_writer::types::Missing;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

impl PartialRelation {
    /// Returns the underlying catalog relation when this is a catalog partial.
    #[must_use = "Inspect the returned catalog relation if present."]
    pub(crate) fn catalog_relation(&self) -> Option<Relation> {
        match *self {
            Self::Catalog(rel) => Some(rel),
            Self::Named(_) => None,
        }
    }

    /// Returns the underlying relation name when this is a named partial.
    #[must_use = "Inspect the returned relation name if present."]
    pub(crate) fn named_relation(&self) -> Option<&RelationName> {
        match self {
            Self::Catalog(_) => None,
            Self::Named(name) => Some(name),
        }
    }
}

impl PartialRead {
    /// Constructs a catalog [`PartialRead`].
    #[must_use = "Record the PartialRead in the file cache or rule answer."]
    pub(crate) fn catalog(relation: Relation, cause: PartialCause, lacking: Missing) -> Self {
        Self {
            relation: relation.into(),
            cause,
            lacking,
        }
    }

    /// Constructs a named [`PartialRead`].
    #[must_use = "Record the PartialRead in the named read result."]
    pub(crate) fn named(name: RelationName, cause: PartialCause, lacking: Missing) -> Self {
        Self {
            relation: name.into(),
            cause,
            lacking,
        }
    }

    /// Returns the catalog relation if this partial read refers to one.
    #[must_use = "Check the returned catalog relation against plan inputs."]
    pub(crate) fn catalog_relation(&self) -> Option<Relation> {
        self.relation.catalog_relation()
    }

    /// Returns the named relation if this partial read refers to one.
    #[must_use = "Check the returned named relation against plan inputs."]
    pub(crate) fn named_relation(&self) -> Option<&RelationName> {
        self.relation.named_relation()
    }
}

impl<S> FileAnswers<S>
where
    S: Tables,
{
    /// Clears previously recorded rule outcomes while retaining vector capacity across files.
    pub fn clear(&mut self) {
        self.rules.clear();
    }
}

/// Publishes split answers after the carry has completed.
#[derive(Debug)]
pub(crate) struct FrontierPublisher<I> {
    /// Recorder bound by rule dispatch at construction.
    instruments: I,
}

impl<I: Instruments> FrontierPublisher<I> {
    /// Bind the recorder once for all files.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
    /// Finalizes counters, queues a non-empty or partial/refused [`QueuedFrontier`] (leaving
    /// partial-free empty cut frontiers implicit), and returns its local [`RuleAnswer`].
    pub(crate) fn finish_cut_rule_frontier<S>(
        &self,
        enabled: &EnabledRule,
        group: GroupKey,
        carry_error: Option<FileRefusal>,
        inputs_carried: Option<Vec<CarriedInput>>,
        partials: Vec<PartialRead>,
        outputs: &mut RuleOutputs<'_, S>,
    ) -> RuleAnswer<S>
    where
        S: Tables,
    {
        let start = self.instruments.enter(ScanPoint::RuleFrontier.into());
        let (frontier_kind, answer) = if let Some(refusal) = carry_error {
            inc_rule(&mut outputs.counters.refused);
            (
                Some(QueuedFrontierKind::Refused(refusal.clone())),
                RuleAnswer::Refused(refusal),
            )
        } else {
            let kind = if let Some(inputs) = inputs_carried {
                inc_rule(&mut outputs.counters.productive);
                let frontier_partials = if partials.is_empty() {
                    Vec::new()
                } else {
                    partials.clone()
                };
                Some(QueuedFrontierKind::Rows {
                    inputs,
                    partial: frontier_partials,
                })
            } else {
                inc_rule(&mut outputs.counters.empty);
                if partials.is_empty() {
                    maybe_push_empty_request_witness(enabled, outputs.queued_frontiers);
                    None
                } else {
                    Some(QueuedFrontierKind::Empty {
                        partial: partials.clone(),
                    })
                }
            };
            (kind, RuleAnswer::Empty { partial: partials })
        };
        if let Some(kind) = frontier_kind {
            outputs.queued_frontiers.push(QueuedFrontier {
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
/// Records at most one partial-free `Empty` witness per `(file, request)` when no frontier has
/// yet been queued for `enabled.request`, so `CrossFileServicePort` can distinguish a completed empty scan
/// from an aborted or never-visited file without materializing one slot per empty cut rule.
pub(crate) fn maybe_push_empty_request_witness(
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

/// Helper to increment a [`RuleCount`] by one.
pub(crate) fn inc_rule(count: &mut RuleCount) {
    *count = RuleCount::from(u64::from(*count).saturating_add(1_u64));
}
