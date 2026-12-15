//! A reader requires a manifest declaration for its relation and derived model.
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_language::{ManifestItem, ManifestReader, WorkspaceMember};

struct ByHand;

impl<Kit: Instruments> ManifestItem<Kit> for ByHand {
    const READER: ManifestReader<WorkspaceMember, (), Kit> = ManifestReader {
        read: |_, _, _, _| {},
        relation: PhantomData,
    };
}

fn main() {}
