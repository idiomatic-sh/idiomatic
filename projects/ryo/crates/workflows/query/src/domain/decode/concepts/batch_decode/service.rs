//! Pure decoding of per-file outcome lists and cross-file answers into [`DecodedAnswer`].
use super::types::{DecodeRefusal, FileOutcomes};
use crate::domain::admit::types::AdmittedRuleSpec;
use crate::domain::decode::service as decode;
use crate::domain::decode::types::{DecodePoint, DecodedAnswer};
use instrumentation::Instruments;
use ryo_engine::{CrossFileAnswer, RuleAnswer};
use ryo_language::FilePath;
use ryo_operators::{PlanNodeId, RuleOrdinal};
use ryo_programs::Programs;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Decodes all per-file outcomes and cross-file answers for one slot into a single
/// [`DecodedAnswer`], returning [`DecodeRefusal`] if any rule answered `RuleAnswer::Refused`.
///
/// # Errors
///
/// Returns [`DecodeRefusal`] when the engine emitted `RuleAnswer::Refused` for any rule.
pub fn decode_slot_answers<S>(
    canonical_paths: &[FilePath],
    specs: &[AdmittedRuleSpec],
    programs: &Programs,
    all_file_outcomes: &[FileOutcomes<S>],
    closed_answers_list: &[CrossFileAnswer<S>],
) -> Result<DecodedAnswer, DecodeRefusal>
where
    S: Tables,
{
    let mut combined = DecodedAnswer::default();

    for file_entry in all_file_outcomes {
        let file_path = canonical_paths
            .get(usize::from(file_entry.file_index))
            .cloned()
            .unwrap_or_default();
        for outcome in &file_entry.outcomes {
            let rule_idx = usize::from(outcome.binding.0);
            let Some(spec) = specs.get(rule_idx) else {
                continue;
            };
            let ordinal = RuleOrdinal::from(u32::try_from(rule_idx).unwrap_or(u32::MAX));
            let emit = ryo_programs::program_emit(programs, ordinal);
            let plan = ryo_programs::program_plan(programs, ordinal);
            let emit_node =
                PlanNodeId::from(u32::try_from(usize::from(emit.step)).unwrap_or(u32::MAX));
            let shape = ryo_operators::prepare::service::shape(plan, emit_node);
            let decoded = match &outcome.answer {
                RuleAnswer::Empty { partial } => {
                    decode::decode_empty_answer(&spec.id, &file_path, partial)
                }
                RuleAnswer::Rows {
                    rows,
                    words,
                    partial,
                } => decode::decode_rows_answer(
                    &spec.id, &file_path, emit, shape, rows, words, partial,
                ),
                RuleAnswer::SyntaxRejected => decode::decode_syntax_rejected(&spec.id, &file_path),
                RuleAnswer::Refused(refusal) => {
                    return Err(DecodeRefusal(refusal.to_string()));
                }
            };
            combined.rows.extend(decoded.rows);
            combined.skipped.extend(decoded.skipped);
            combined.unknowns.extend(decoded.unknowns);
        }
    }

    for closed in closed_answers_list {
        let rule_idx = usize::try_from(u32::from(closed.rule)).unwrap_or(usize::MAX);
        let Some(spec) = specs.get(rule_idx) else {
            continue;
        };
        let emit = ryo_programs::program_emit(programs, closed.rule);
        let plan = ryo_programs::program_plan(programs, closed.rule);
        let emit_node = PlanNodeId::from(u32::try_from(usize::from(emit.step)).unwrap_or(u32::MAX));
        let shape = ryo_operators::prepare::service::shape(plan, emit_node);
        let repo_path = FilePath::default();
        let mut decoded = match &closed.answer {
            RuleAnswer::Empty { partial } => {
                decode::decode_empty_answer(&spec.id, &repo_path, partial)
            }
            RuleAnswer::Rows {
                rows,
                words,
                partial,
            } => {
                decode::decode_rows_answer(&spec.id, &repo_path, emit, shape, rows, words, partial)
            }
            RuleAnswer::SyntaxRejected => decode::decode_syntax_rejected(&spec.id, &repo_path),
            RuleAnswer::Refused(refusal) => {
                return Err(DecodeRefusal(refusal.to_string()));
            }
        };
        decode::append_cross_file_extras(&spec.id, &closed.skipped, &closed.partial, &mut decoded);
        combined.rows.extend(decoded.rows);
        combined.skipped.extend(decoded.skipped);
        combined.unknowns.extend(decoded.unknowns);
    }

    Ok(combined)
}

/// Decode file and closed answers for one slot.
pub(crate) struct SlotDecoder<I> {
    /// Measurement adapter bound by the use case.
    instruments: I,
}

impl<I> SlotDecoder<I>
where
    I: Instruments,
{
    /// Bind this owner to the caller's measurement adapter.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Decode file and closed answers for one slot.
    ///
    /// # Errors
    /// Returns the refusal raised by a malformed slot answer.
    pub(crate) fn decode_slot_answers<S>(
        &self,
        canonical_paths: &[FilePath],
        specs: &[AdmittedRuleSpec],
        programs: &Programs,
        all_file_outcomes: &[FileOutcomes<S>],
        closed_answers_list: &[CrossFileAnswer<S>],
    ) -> Result<DecodedAnswer, DecodeRefusal>
    where
        S: Tables,
    {
        self.instruments.measure(DecodePoint::Decode.into(), || {
            decode_slot_answers(
                canonical_paths,
                specs,
                programs,
                all_file_outcomes,
                closed_answers_list,
            )
        })
    }
}
