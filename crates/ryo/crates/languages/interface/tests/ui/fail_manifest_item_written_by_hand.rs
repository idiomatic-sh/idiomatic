//! manifest_item_written_by_hand: the compiler rejects this.

use core::marker::PhantomData;
use ryo_language::{
    ManifestInput, ManifestItem, ManifestReader, Rows, Symbols, WorkspaceMember, WorkspaceMemberRow,
};

struct ByHand;

fn read(
    _input: &ManifestInput<'_, ()>,
    _symbols: &mut Symbols,
    _out: &mut dyn Rows<WorkspaceMemberRow>,
) {
}

impl ManifestItem for ByHand {
    type Relation = WorkspaceMember;
    type Derived = ();

    const READER: ManifestReader<WorkspaceMember, ()> = ManifestReader {
        read,
        relation: PhantomData,
    };
}

fn main() {}
