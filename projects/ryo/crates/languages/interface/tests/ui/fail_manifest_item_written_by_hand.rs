//! A reader requires a manifest declaration for its relation and derived model.
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest_item::interface::ManifestItemServicePort as ManifestItem;
use ryo_relations::catalog::schema::WorkspaceMember;

struct ByHand;

impl<Kit: Instruments> ManifestItem<Kit> for ByHand {
    const READER: ManifestReader<WorkspaceMember, (), Kit> = ManifestReader::Declared {
        read: |_, _, _, _| {},
        relation: PhantomData,
    };
}

fn main() {}
