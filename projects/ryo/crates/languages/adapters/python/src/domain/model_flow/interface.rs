//! The `model_flow` concept's interface.

use super::types::{FlowModel, KeyPlace};
use crate::domain::model_reaching::types::FlowSource;
use ryo_language::Count;

/// The `model_flow` concept interface.
pub(crate) trait ModelFlow {
    /// Bound whole-file operations.
    type Builder<I: ryo_language::Instruments>: BuildFlow;

    /// Bind the provider's measuring kit at link time.
    fn builder<I>(
        &self,
        instruments: I,
        mutations: crate::domain::model_reaching::types::MutationBuilder<I>,
    ) -> Self::Builder<I>
    where
        I: ryo_language::Instruments;

    /// Lists the reads by the name each reads, in evaluation order under one name: one sort of the reads, made once for a file.
    fn list_reads(&self, model: &mut FlowModel);

    /// Lists the shadows by the binding of each, in evaluation order under one binding: one sort of the shadows, made once for a
    /// file.
    fn list_shadows(&self, model: &mut FlowModel);

    /// Lists the reads by the name expression of each: one sort of the reads, made once for a file.
    fn list_reads_by_node(&self, model: &mut FlowModel);

    /// The places, among the reads or the shadows, of the entries of a list by key that hold `key`, in evaluation order.
    fn listed<'a, K>(&self, list: &'a [KeyPlace<K>], key: K) -> impl Iterator<Item = Count> + 'a
    where
        K: Copy + Ord;
}

/// Builds the file's flow model.
pub(crate) trait BuildFlow {
    /// Interprets the schedule of one file. A schedule whose phases or alternatives do not pair up leaves the flow incomplete.
    fn build(&self, model: &mut FlowModel, source: FlowSource<'_, '_, '_>);
}
