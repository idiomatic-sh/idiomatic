//! Fixed-point step locality classification and file-hosted reader binding checks.

use crate::expansion::service::{calls, emit, readers, shape};
use crate::expansion::types::Steps;
use crate::lower::types::RuleEmit;
use crate::partition::concepts::anchors::service::{is_file_hosted, is_wide_base};
use crate::partition::concepts::anchors::types::{AnchorMode, BaseScope, HostedFileColumns};
use crate::partition::concepts::classify::service::StepClassifier;
use crate::partition::concepts::classify::types::LocalClassCandidate;
use crate::partition::concepts::columns::service::{
    equality_columns, find_column_kind, flattened_condition, locality_at,
};
use crate::partition::concepts::columns::types::{EqualityPair, Locality};
use crate::partition::concepts::subtree::service::ClassConfinement;
use crate::partition::concepts::subtree::types::ClassCheck;
use instrumentation::Instruments;
use ryo_operators::{OperatorCall, RuleOrdinal, SelectArguments, StepNumber, StepScope};
use ryo_relations::catalog::types::Relation;
use ryo_table::table::types::{CellKind, Count, NameText};
use std::collections::BTreeSet;

/// Whether a file-hosted base is bound by a file column in every reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileBinding {
    /// Every reader binds the hosted base by `File`.
    Bound,
    /// At least one reader fails to bind the hosted base by `File`.
    Unbound,
}

/// Per-step locality used for the cut and the corresponding worker scopes.
pub(crate) struct OrdinaryScopes {
    /// Ordinary classification before any slicing.
    pub local: Vec<Locality>,
    /// Worker scope of each classified step, in ordinal order.
    pub scopes: Vec<StepScope>,
}

/// Classify ordinary step locality and convert it to worker scopes.
#[derive(Debug)]
pub(crate) struct RuleLocality<I> {
    /// Check the sole candidate for class confinement.
    classes: ClassConfinement<I>,
    /// Propagate input locality once for each fixed-point iteration.
    classifier: StepClassifier<I>,
    /// Shared with the enclosing partition service.
    instruments: I,
}

impl<I: Instruments> RuleLocality<I> {
    /// Bind the recorder once for the lifetime of the planner.
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            classes: ClassConfinement::new(instruments.clone()),
            classifier: StepClassifier::new(instruments.clone()),
            instruments,
        }
    }

    /// Solve the fixed point for ordinary execution before testing file slices.
    pub(crate) fn classify_scopes(&self, steps: &Steps, rule: RuleOrdinal) -> OrdinaryScopes {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::classify_scopes)).into(),
            || {
                let local = self.compute_local_steps(steps, rule, AnchorMode::Ordinary, &[]);
                let scopes: Vec<StepScope> = local
                    .iter()
                    .map(|&loc| match loc {
                        Locality::Local => StepScope::PerFile,
                        Locality::Wide => StepScope::CrossFile,
                    })
                    .collect();
                OrdinaryScopes { local, scopes }
            },
        )
    }

    /// Fixed-point locality classification rejecting file-hosted tables whose readers do not bind `File`.
    pub(crate) fn compute_local_steps(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        mode: AnchorMode,
        sliced_held: &[Relation],
    ) -> Vec<Locality> {
        let mut excluded = BTreeSet::new();
        loop {
            let local = self.file_steps_by(steps, rule, mode, sliced_held, &excluded);
            let mut loose = Vec::new();
            for (place, &loc) in local.iter().enumerate() {
                let step_num = StepNumber::from(place);
                if loc == Locality::Local
                    && matches!(calls(steps).get(place), Some(OperatorCall::Base(_)))
                    && is_wide_base(steps, step_num, sliced_held) == BaseScope::Wide
                    && is_file_hosted(steps, step_num) == HostedFileColumns::HasFileColumn
                    && slice_readers_bind_file(steps, rule, step_num, &local)
                        == FileBinding::Unbound
                {
                    loose.push(step_num);
                }
            }
            if loose.is_empty() {
                return local;
            }
            excluded.extend(loose);
        }
    }

    /// Classify steps, trying local `subtree-class` promotion when a single class step exists.
    fn file_steps_by(
        &self,
        steps: &Steps,
        rule: RuleOrdinal,
        mode: AnchorMode,
        sliced_held: &[Relation],
        excluded: &BTreeSet<StepNumber>,
    ) -> Vec<Locality> {
        let classes: Vec<StepNumber> = calls(steps)
            .iter()
            .enumerate()
            .filter_map(|(idx, call)| {
                matches!(call, OperatorCall::SubtreeClass(_)).then_some(StepNumber::from(idx))
            })
            .take(2)
            .collect();
        if let [class_step] = classes.as_slice() {
            let local = self.classifier.classify(
                steps,
                mode,
                sliced_held,
                excluded,
                LocalClassCandidate::At(*class_step),
            );
            if locality_at(&local, *class_step) == Locality::Local
                && self
                    .classes
                    .is_local_class(steps, rule, &local, *class_step)
                    == ClassCheck::Local
            {
                return local;
            }
        }
        self.classifier.classify(
            steps,
            mode,
            sliced_held,
            excluded,
            LocalClassCandidate::Absent,
        )
    }
}

/// Verify every reader of a file-hosted base binds it by `File` to a file-local side.
fn slice_readers_bind_file(
    steps: &Steps,
    rule: RuleOrdinal,
    base: StepNumber,
    local: &[Locality],
) -> FileBinding {
    if matches!(emit(steps, rule), RuleEmit::Written(written) if written.step == base) {
        return FileBinding::Unbound;
    }
    for &reader in readers(steps, base) {
        if locality_at(local, reader) != Locality::Local {
            return FileBinding::Unbound;
        }
        let Some(call) = calls(steps).get(usize::from(reader)) else {
            return FileBinding::Unbound;
        };
        if let OperatorCall::Antijoin(anti) = call {
            if anti.right != base || anti.left == base {
                return FileBinding::Unbound;
            }
            let base_shape = shape(steps, base);
            let keyed = anti.right_on.iter().any(|name| {
                find_column_kind(base_shape, NameText::from(name.as_ref())) == Some(CellKind::File)
            });
            if !keyed {
                return FileBinding::Unbound;
            }
        } else if let OperatorCall::Select(select) = call {
            if select_binds_base_by_file(steps, select, base) == FileBinding::Unbound {
                return FileBinding::Unbound;
            }
        } else {
            return FileBinding::Unbound;
        }
    }
    FileBinding::Bound
}

/// Report whether every occurrence of `base` in `select` participates in a `File = File` join.
fn select_binds_base_by_file(
    steps: &Steps,
    select: &SelectArguments,
    base: StepNumber,
) -> FileBinding {
    if select.sources.len() < 2 {
        return FileBinding::Unbound;
    }
    let terms = flattened_condition(&select.condition);
    let bound = select.sources.iter().enumerate().all(|(alias, source)| {
        if source.step != base {
            return true;
        }
        let target = Count::from(alias);
        terms.iter().any(|term| {
            let Some(EqualityPair { left, right }) = equality_columns(steps, select, term) else {
                return false;
            };
            left.kind == CellKind::File
                && right.kind == CellKind::File
                && left.source != right.source
                && (left.source == target || right.source == target)
        })
    });
    if bound {
        FileBinding::Bound
    } else {
        FileBinding::Unbound
    }
}
