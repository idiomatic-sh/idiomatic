//! Kind vocabulary assembly.
use crate::connection::concepts::vocabulary::types::WalkKinds;
use ryo_relations::table::types::NameText;
/// Assemble grammar spellings in numeric order.
pub trait KindIndexServicePort {
    /// Collect every declared spelling, preserving empty entries.
    fn collect_names(&self, names: impl Iterator<Item = NameText<'static>>) -> WalkKinds;
}
