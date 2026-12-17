//! A reader can write only its declared row even when the destination stores every relation.
use core::marker::PhantomData;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_relations::catalog::schema::{PackageDependency, WorkspaceMemberRow};
use ryo_relations::cells::types::FileId;
use ryo_language::connection::concepts::manifest::types::ManifestEmission;

const READER: ManifestReader<PackageDependency, (), (), ProjectFileRows> = ManifestReader::Declared {
    read: |_, _, _, mut out| {
        out.extend([ManifestEmission::<PackageDependency>::Write(WorkspaceMemberRow {
            workspace: FileId::from(1_u32),
            package: FileId::from(2_u32),
        })]);
    },
    relation: PhantomData,
};

fn main() {
    let _ = READER;
}
