//! Single-binding equi-join connectivity probe over unused general conjuncts.

use super::super::super::super::errors::CompareCompileError;
use super::super::super::ir::schema::{BindingIndex, CompiledJoinKeyPair};
use super::super::constants::PROBE_KEYS_RETAIN_CAP;
use super::super::types::{ConjunctStatus, EquiMatch};
use super::CompareCompilerService;
use instrumentation::Instruments;
use ryo_language::Flag;
use ryo_plan::compare_plan::concepts::compare_lowerer::interface::CompareLowererServicePort;
use ryo_plan::compare_plan::types::ComparePredicate;
use std::collections::BTreeSet;

impl<L: CompareLowererServicePort, I: Instruments> CompareCompilerService<L, I> {
    /// Report whether candidate binding `cand` connects to `joined` via any unused equi-join key.
    pub(super) fn binding_connects(
        &self,
        cand: BindingIndex,
        general_conjuncts: &[&ComparePredicate],
        status: &[ConjunctStatus],
        joined: &BTreeSet<BindingIndex>,
        scratch: &mut Vec<CompiledJoinKeyPair>,
    ) -> Result<Flag, CompareCompileError> {
        for (idx, conj) in general_conjuncts.iter().enumerate() {
            if status.get(idx).copied() != Some(ConjunctStatus::Unused) {
                continue;
            }
            scratch.clear();
            if scratch.capacity() > PROBE_KEYS_RETAIN_CAP {
                scratch.shrink_to(PROBE_KEYS_RETAIN_CAP);
            }
            if self.extract_equi_keys(conj, joined, cand, scratch)? != EquiMatch::None {
                return Ok(Flag::Raised);
            }
        }
        Ok(Flag::Lowered)
    }
}
