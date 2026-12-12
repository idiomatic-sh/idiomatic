//! manifest_item_written_by_hand: the compiler rejects this.

use core::marker::PhantomData;
use ryo_language::{
    ManifestInput, ManifestItem, ManifestReader, Rows, Symbols, WorkspaceMember, WorkspaceMemberRow,
};

struct ByHand;

fn read<Kit: instrumentation::Instruments>(
    _: &Kit,
    _input: &ManifestInput<'_, ()>,
    _symbols: &mut Symbols,
    _out: &mut dyn Rows<WorkspaceMemberRow>,
) {
}

impl<Kit: instrumentation::Instruments> ManifestItem<Kit> for ByHand {
    type Relation = WorkspaceMember;
    type Derived = ();

    const READER: ManifestReader<WorkspaceMember, (), Kit> = ManifestReader {
        read,
        relation: PhantomData,
    };
}

fn main() {}
