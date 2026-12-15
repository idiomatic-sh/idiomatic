//! A reader can write only its declared row even when the destination stores every relation.
use core::marker::PhantomData;
use ryo_language::{
    FileId, ManifestReader, PackageDependency, ProjectFileRows, Rows, WorkspaceMemberRow,
};

const READER: ManifestReader<PackageDependency, (), (), ProjectFileRows> = ManifestReader {
    read: |_, _, _, mut out| {
        out.write(WorkspaceMemberRow {
            workspace: FileId::from(1_u32),
            package: FileId::from(2_u32),
        });
    },
    relation: PhantomData,
};

fn main() {
    let _ = READER;
}
