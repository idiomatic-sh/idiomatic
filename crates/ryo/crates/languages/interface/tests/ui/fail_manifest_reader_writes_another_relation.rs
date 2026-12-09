//! manifest_reader_writes_another_relation: the compiler rejects this.

use core::marker::PhantomData;
use ryo_language::{ManifestInput, ManifestReader, PackageDependency, RowWriter, Symbols};

fn read(_input: &ManifestInput<'_, ()>, _symbols: &mut Symbols, _out: &mut dyn RowWriter) {}

const READER: ManifestReader<PackageDependency, ()> = ManifestReader {
    read,
    relation: PhantomData,
};

fn main() {
    let _ = READER;
}
