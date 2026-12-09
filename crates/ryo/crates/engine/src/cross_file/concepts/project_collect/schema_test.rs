//! Unit tests for observation sorting/deduplication, receipt matching, and packed slice writing.

use super::schema::{ReceiptCheck, observe_sorted_entries, receipt_matches, write_packed_slice};
use instrumentation::Off;
use ryo_language::{
    EntryObservation, FilePath, FileProject, ObservedEntries, ObservedEntryState, ProjectEntries,
    ProjectSearchScope,
};
use ryo_relations::FileId;
use ryo_store::{ColumnPoolService, Stores};
use ryo_symbols::{FrozenDictionary, Intern as _, Lookup as _, TextBytes, TextId};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, Count, RowCount, RowNumber, Shape, ShapeColumn,
    StoreFactory as _, StoredRead as _, TableWrite as _, Tables as _, WorkerShare,
};
use std::path::Path;
use std::sync::Mutex;

struct RecordingObserver {
    calls: Mutex<Vec<Vec<FilePath>>>,
    scope: ProjectSearchScope,
}

impl FileProject for RecordingObserver {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::File
    }

    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(paths.to_vec());
        ObservedEntries::new(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state: ObservedEntryState::File,
                })
                .collect(),
        )
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

#[test]
fn observe_sorted_entries_sorts_dedups_and_verifies_receipt() {
    let obs = RecordingObserver {
        calls: Mutex::new(Vec::new()),
        scope: ProjectSearchScope::Undeclared,
    };
    let mut entries = ProjectEntries(vec![
        FilePath::from("b.txt".to_owned()),
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ]);
    let observed = observe_sorted_entries(&obs, &mut entries);
    let calls = obs
        .calls
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    assert_eq!(calls.len(), 1_usize);
    assert_eq!(
        calls[0],
        vec![
            FilePath::from("a.txt".to_owned()),
            FilePath::from("b.txt".to_owned()),
        ]
    );
    assert_eq!(
        receipt_matches(&observed, observed.as_slice()),
        ReceiptCheck::Matches
    );
    assert_eq!(receipt_matches(&observed, &[]), ReceiptCheck::Mismatched);
}

#[test]
fn write_packed_slice_replaces_file_and_interns_symbols() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut store = factory.worker(WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("name".to_owned()),
            kind: CellKind::Symbol,
        },
    ]);
    let mut src_dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let sym = src_dict.intern(TextBytes::from(&b"pkg"[..]));
    let frozen = ryo_symbols::intern::service::freeze(src_dict);

    let prep = store.prepare(&shape);
    let mut writer = store.write(&prep, RowCount::from(1_usize));
    writer.row(&[
        CellWord::from(0_u64),
        CellWord::from(u64::from(u32::from(sym))),
    ]);
    let table = writer.finish();
    let packed =
        super::schema::pack_whole_table(&mut store, &table, Count::from(2_usize)).expect("pack");

    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let buf_prep = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let mut filler = ryo_operators::run::service::write_filled(&mut buffers, &buf_prep);
    let mut dst_dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let rows = write_packed_slice(
        Some(&packed),
        &[CellKind::File, CellKind::Symbol],
        &frozen,
        FileId::from(9_u32),
        &mut dst_dict,
        &mut filler,
    );
    assert_eq!(rows, Count::from(1_usize));
    let validated = ryo_operators::run::service::filled(&mut buffers, filler).expect("filled");
    let out_table = ryo_operators::run::service::bound(&buffers, &validated);
    let reader = ryo_operators::run::service::read(&mut buffers, &out_table);
    assert_eq!(
        reader.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32)),
        CellWord::from(9_u64)
    );
    let sym_cell = reader.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32));
    let mapped = TextId::from(u32::try_from(u64::from(sym_cell)).unwrap_or(u32::MAX));
    assert_eq!(<&[u8]>::from(dst_dict.text(mapped)), b"pkg");
}
