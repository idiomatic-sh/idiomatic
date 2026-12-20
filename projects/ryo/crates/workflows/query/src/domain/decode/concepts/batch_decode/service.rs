//! Pure decoding of per-file outcome lists and cross-file answers into [`DecodedAnswer`].
use super::interface::{BatchDecodeServicePort, SlotDecodeServicePort};
use super::types::{DecodeRefusal, FileOutcomes};
use crate::domain::admit::types::AdmittedRuleSpec;
use crate::domain::decode::interface::{DecodeServicePort, DecodeTableServicePort as _};
use crate::domain::decode::types::{DecodePoint, DecodedAnswer};
use instrumentation::Instruments;
use ryo_engine::cross_file::types::CrossFileAnswer;
use ryo_engine::scan::types::RuleAnswer;
use ryo_language::author::types::FilePath;
use ryo_operators::prepare::types::{PreparedNode, RuleOrdinal};
use ryo_operators::steps::types::PlanNodeId;
use ryo_programs::load::types::{ProgramEmitView, ProgramPlanView, Programs};
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::table::types::{Count, TableOrdinal};

/// Pure batched slot decoder bound to a [`DecodeServicePort`] and measurement adapter.
#[derive(Clone, Debug)]
pub(super) struct BatchDecodeService<D, I> {
    /// Single-answer decoder used for each per-file and cross-file rule answer.
    decode: D,
    /// Measurement adapter bound by the composing root.
    instruments: I,
}

impl<D, I> BatchDecodeService<D, I>
where
    D: DecodeServicePort,
    I: Instruments,
{
    /// Bind the answer decoder and measurement adapter at construction.
    pub(super) const fn new(decode: D, instruments: I) -> Self {
        Self {
            decode,
            instruments,
        }
    }
}

/// Borrowed slot-decoding session binding a [`BatchDecodeService`] owner and one slot's answers.
pub(super) struct BatchDecodeReader<'a, B, A> {
    /// Owning batch decoder service.
    service: &'a B,
    /// Per-file outcomes emitted by scan workers for this slot.
    file_outcomes: &'a [FileOutcomes<A>],
    /// Cross-file answers emitted for this slot.
    closed_answers: &'a [CrossFileAnswer<A>],
}

impl<'a, B, A> BatchDecodeReader<'a, B, A> {
    /// Bind the owning batch decoder and one slot's per-file and cross-file answer slices.
    pub(super) const fn with(
        service: &'a B,
        file_outcomes: &'a [FileOutcomes<A>],
        closed_answers: &'a [CrossFileAnswer<A>],
    ) -> Self {
        Self {
            service,
            file_outcomes,
            closed_answers,
        }
    }
}

impl<'a, B, A> From<(&'a B, &'a [FileOutcomes<A>], &'a [CrossFileAnswer<A>])>
    for BatchDecodeReader<'a, B, A>
{
    fn from(
        (service, file_outcomes, closed_answers): (
            &'a B,
            &'a [FileOutcomes<A>],
            &'a [CrossFileAnswer<A>],
        ),
    ) -> Self {
        Self::with(service, file_outcomes, closed_answers)
    }
}

impl<D, I> BatchDecodeServicePort for BatchDecodeService<D, I>
where
    D: DecodeServicePort,
    I: Instruments,
{
    type Kit = I;

    fn decode_observer(&self) -> &Self::Kit {
        &self.instruments
    }

    type Session<'a, A>
        = BatchDecodeReader<'a, Self, A>
    where
        Self: 'a,
        A: StoredReadServicePort + 'a;
}

impl<D, I, A> SlotDecodeServicePort for BatchDecodeReader<'_, BatchDecodeService<D, I>, A>
where
    D: DecodeServicePort,
    I: Instruments,
    A: StoredReadServicePort,
{
    fn decode_slot_answers(
        self,
        canonical_paths: &[FilePath],
        specs: &[AdmittedRuleSpec],
        programs: &Programs,
    ) -> Result<DecodedAnswer, DecodeRefusal> {
        self.service
            .decode_observer()
            .measure(DecodePoint::Decode.into(), || {
                let mut combined = DecodedAnswer::default();

                for file_entry in self.file_outcomes {
                    let file_path = canonical_paths
                        .get(usize::from(file_entry.file_index))
                        .cloned()
                        .unwrap_or_default();
                    for outcome in &file_entry.outcomes {
                        let rule_idx = usize::from(outcome.binding.0);
                        let Some(spec) = specs.get(rule_idx) else {
                            continue;
                        };
                        let ordinal = RuleOrdinal::from(checked_ordinal(outcome.binding.0)?.0);
                        let emit = ProgramEmitView::from((programs, ordinal))
                            .0
                            .map_err(|refusal| DecodeRefusal(refusal.to_string()))?;
                        let plan = ProgramPlanView::from((programs, ordinal))
                            .0
                            .map_err(|refusal| DecodeRefusal(refusal.to_string()))?;
                        let emit_node = PlanNodeId::from(
                            checked_ordinal(Count::from(usize::from(emit.step)))?.0,
                        );
                        let shape = PreparedNode::from((plan, emit_node)).shape;
                        let decoded = match &outcome.answer {
                            RuleAnswer::Empty { partial } => self
                                .service
                                .decode
                                .decode_empty_answer(&spec.id, &file_path, partial),
                            RuleAnswer::Rows {
                                rows,
                                words,
                                partial,
                            } => D::Table::from((&self.service.decode, rows)).decode_rows_answer(
                                &spec.id, &file_path, emit, shape, words, partial,
                            ),
                            RuleAnswer::SyntaxRejected => self
                                .service
                                .decode
                                .decode_syntax_rejected(&spec.id, &file_path),
                            RuleAnswer::Refused(refusal) => {
                                return Err(DecodeRefusal(refusal.to_string()));
                            }
                        };
                        combined.rows.extend(decoded.rows);
                        combined.skipped.extend(decoded.skipped);
                        combined.unknowns.extend(decoded.unknowns);
                    }
                }

                for closed in self.closed_answers {
                    let rule_idx = usize::try_from(u32::from(closed.rule)).unwrap_or(usize::MAX);
                    let Some(spec) = specs.get(rule_idx) else {
                        continue;
                    };
                    let emit = ProgramEmitView::from((programs, closed.rule))
                        .0
                        .map_err(|refusal| DecodeRefusal(refusal.to_string()))?;
                    let plan = ProgramPlanView::from((programs, closed.rule))
                        .0
                        .map_err(|refusal| DecodeRefusal(refusal.to_string()))?;
                    let emit_node =
                        PlanNodeId::from(checked_ordinal(Count::from(usize::from(emit.step)))?.0);
                    let shape = PreparedNode::from((plan, emit_node)).shape;
                    let repo_path = FilePath::default();
                    let mut decoded = match &closed.answer {
                        RuleAnswer::Empty { partial } => self
                            .service
                            .decode
                            .decode_empty_answer(&spec.id, &repo_path, partial),
                        RuleAnswer::Rows {
                            rows,
                            words,
                            partial,
                        } => D::Table::from((&self.service.decode, rows))
                            .decode_rows_answer(&spec.id, &repo_path, emit, shape, words, partial),
                        RuleAnswer::SyntaxRejected => self
                            .service
                            .decode
                            .decode_syntax_rejected(&spec.id, &repo_path),
                        RuleAnswer::Refused(refusal) => {
                            return Err(DecodeRefusal(refusal.to_string()));
                        }
                    };
                    self.service.decode.append_cross_file_extras(
                        &spec.id,
                        &closed.skipped,
                        &closed.partial,
                        &mut decoded,
                    );
                    combined.rows.extend(decoded.rows);
                    combined.skipped.extend(decoded.skipped);
                    combined.unknowns.extend(decoded.unknowns);
                }

                Ok(combined)
            })
    }
}

/// Refuse an answer whose ordinal cannot address a prepared plan.
fn checked_ordinal(index: Count) -> Result<TableOrdinal, DecodeRefusal> {
    u32::try_from(usize::from(index))
        .map(TableOrdinal)
        .map_err(|error| DecodeRefusal(error.to_string()))
}
