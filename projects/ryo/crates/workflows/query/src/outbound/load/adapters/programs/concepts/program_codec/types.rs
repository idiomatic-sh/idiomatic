//! Conversion from the domain admission policy into its four binary flags.

use super::super::pack_wire::types::WireTag;
use ryo_programs::load::types::{Admission, HostFiles, HostSlicing, InventoryNeed, LayoutUse};

/// File keying, slicing, inventory and layout in pack order.
pub(in crate::outbound::load::adapters::programs) struct AdmissionTags(
    pub(in crate::outbound::load::adapters::programs) [WireTag; 4],
);

impl From<Admission> for AdmissionTags {
    fn from(admission: Admission) -> Self {
        let files_tag = match admission.file_cells {
            HostFiles::Keyed => 0_u8,
            HostFiles::Unkeyed => 1_u8,
        };
        let slice_tag = match admission.sliced_host {
            HostSlicing::Sliced => 0_u8,
            HostSlicing::Unsliced => 1_u8,
        };
        let inv_tag = match admission.file_inventory {
            InventoryNeed::Needed => 0_u8,
            InventoryNeed::Unneeded => 1_u8,
        };
        let layout_tag = match admission.layout {
            LayoutUse::Proved => 0_u8,
            LayoutUse::Unproved => 1_u8,
        };

        Self([files_tag, slice_tag, inv_tag, layout_tag].map(WireTag))
    }
}
