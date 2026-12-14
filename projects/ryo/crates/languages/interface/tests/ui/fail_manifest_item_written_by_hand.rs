//! A reader requires a manifest declaration for its relation and derived model.
use ryo_language::{ManifestItem, ManifestReader, WorkspaceMember};

struct ByHand;

impl<Kit: instrumentation::Instruments> ManifestItem<Kit> for ByHand {
    const READER: ManifestReader<WorkspaceMember, (), Kit> = ManifestReader {
        read: |_, _, _, _| {},
        relation: core::marker::PhantomData,
    };
}

fn main() {}
