//! manifest_reader_writes_another_relation: the compiler rejects this.

use core::marker::PhantomData;
use ryo_language::{
    ManifestInput, ManifestReader, PackageDependency, Rows, Symbols, WorkspaceMemberRow,
};

fn read(
    _: &instrumentation::Off,
    _input: &ManifestInput<'_, ()>,
    _symbols: &mut Symbols,
    _out: &mut dyn Rows<WorkspaceMemberRow>,
) {
}

const READER: ManifestReader<PackageDependency, (), instrumentation::Off> = ManifestReader {
    read,
    relation: PhantomData,
};

fn main() {
    let _ = READER;
}
