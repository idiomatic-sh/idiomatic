//! Conversion from the domain admission policy into its four binary flags.
use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::WireTag;
use ryo_programs::{Admission, HostFiles, HostSlicing, InventoryNeed, LayoutUse};

/// File keying, slicing, inventory and layout in pack order.
pub(super) struct AdmissionTags(pub(super) [WireTag; 4]);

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

impl TryFrom<AdmissionTags> for Admission {
    type Error = PackDecodeFault;
    fn try_from(tags: AdmissionTags) -> Result<Self, Self::Error> {
        let [files_tag, slice_tag, inv_tag, layout_tag] = tags.0;
        let file_cells = match files_tag.0 {
            0_u8 => HostFiles::Keyed,
            1_u8 => HostFiles::Unkeyed,
            2..=u8::MAX => return Err(PackDecodeFault::InvalidPayload),
        };
        let sliced_host = match slice_tag.0 {
            0_u8 => HostSlicing::Sliced,
            1_u8 => HostSlicing::Unsliced,
            2..=u8::MAX => return Err(PackDecodeFault::InvalidPayload),
        };
        let file_inventory = match inv_tag.0 {
            0_u8 => InventoryNeed::Needed,
            1_u8 => InventoryNeed::Unneeded,
            2..=u8::MAX => return Err(PackDecodeFault::InvalidPayload),
        };
        let layout = match layout_tag.0 {
            0_u8 => LayoutUse::Proved,
            1_u8 => LayoutUse::Unproved,
            2..=u8::MAX => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(Admission {
            file_cells,
            sliced_host,
            file_inventory,
            layout,
        })
    }
}
