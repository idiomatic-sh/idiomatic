//! Exercises handoff behavior through the table ports.
use crate::worker_transfer::CarryNumbers;
use crate::worker_transfer::WorkerTransfer;
mod streaming_transfer;
mod worker_transfer;
mod worker_transfer_fixture;
use worker_transfer_fixture::{
    CountingStore, NamedNumbers, Numbers, Payload, assert_rows, rows, written,
};
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;
use ryo_table::{CellKind, CellWord, ColumnNumber, StoredRead as _, TableError};

#[test]
fn worker_translates_only_the_retained_cells() {
    fn send_sync_static<T>(_: &T)
    where
        T: Send + Sync + 'static,
    {
    }
    let _profile = dhat::Profiler::builder().testing().build();
    repeated_empty_transfers_allocate_nothing();
    let mut store = CountingStore::default();
    let schema = &[
        CellKind::File,
        CellKind::Node,
        CellKind::Symbol,
        CellKind::Number,
    ];
    let table = rows(schema, &[&[1, 7, 3, 18], &[2, u64::MAX, u64::MAX, 15]]);
    let mut map = Numbers::default();
    let packed = WorkerTransfer::new(&mut store, &mut map)
        .pack(&table, 1.into(), &[0, 1, 2].map(ColumnNumber::from))
        .expect("carry mapped");
    send_sync_static(&packed);
    assert_rows(
        &packed,
        &[
            &[3, (3_u64 << 32_i32) | 7, 7, u64::MAX],
            &[4, u64::MAX, u64::MAX, u64::MAX],
        ],
    );
    assert_eq!(
        (map.files, map.words),
        (2, 1),
        "home once, away once, raw null unchanged"
    );
    let empty = written(schema, 0);
    let empty_block = WorkerTransfer::new(&mut store, &mut map)
        .pack(&empty, 1.into(), &[])
        .expect("empty carry");
    assert_eq!(map.files, 3, "empty carry visits home");
    assert_rows(&empty_block, &[]);
    assert_eq!(
        empty_block.home,
        0.into(),
        "empty block uses the shared empty origin"
    );
    let homes = rows(&[CellKind::File], &[&[1], &[1]]);
    let all_home = WorkerTransfer::new(&mut store, &mut map)
        .pack(&homes, 1.into(), &[0.into()])
        .expect("constant home");
    assert!(matches!(all_home.columns[0].1, Payload::Constant(word) if word == 3.into()));
    let accepted = store.blocks;
    assert_eq!(
        WorkerTransfer::new(&mut store, &mut map).pack(&empty, 17.into(), &[]),
        Err(TableError::UnboundFile { file: 17.into() })
    );
    for (kind, raw, err) in [
        (
            CellKind::Node,
            1_u64 << 35_i32,
            TableError::UnboundNode {
                node: (1_u64 << 35_i32).into(),
            },
        ),
        (CellKind::Symbol, 17, TableError::MissingPublicNull),
        (
            CellKind::Symbol,
            33,
            TableError::UnboundWord { word: 33.into() },
        ),
        (
            CellKind::File,
            17,
            TableError::UnboundFile { file: 17.into() },
        ),
    ] {
        let source = rows(&[kind], &[&[raw]]);
        assert_eq!(
            WorkerTransfer::new(&mut store, &mut map)
                .pack(&source, 0.into(), &[0.into()])
                .expect_err("mapper refuses"),
            err,
            "first refusal"
        );
    }
    assert_eq!(
        store.blocks, accepted,
        "a failed translation submitted no partial block"
    );
    let bad_tail = rows(&[CellKind::File, CellKind::Symbol], &[&[1, 33]]);
    assert_eq!(
        WorkerTransfer::new(&mut store, &mut map).pack(&bad_tail, 1.into(), &[0.into(), 1.into()]),
        Err(TableError::UnboundWord { word: 33.into() })
    );
    assert_eq!(
        store.blocks, accepted,
        "valid first column was not partially submitted"
    );
    repeated_paths_and_spellings_share_destination_ids(&mut store);
    let symbol = [3_u64];
    let mut prior = None;
    for count in [1000, 4000] {
        let source = rows(&[CellKind::Symbol], &vec![symbol.as_slice(); count]);
        let before = dhat::HeapStats::get();
        let translated = WorkerTransfer::new(&mut store, &mut map)
            .pack(&source, 1.into(), &[0.into()])
            .expect("translate symbols");
        let after = dhat::HeapStats::get();
        assert_eq!(translated.cell(0.into(), 0.into()), 7.into());
        assert!(
            matches!(translated.columns[0].1, Payload::Constant(_)),
            "translated buffer was temporary"
        );
        let bytes = after.total_bytes - before.total_bytes;
        let allocations = after.total_blocks - before.total_blocks;
        if let Some((old_bytes, old_allocations)) = prior {
            assert_eq!(
                bytes - old_bytes,
                3000 * std::mem::size_of::<CellWord>() as u64,
                "one translated word per additional row"
            );
            assert_eq!(
                allocations, old_allocations,
                "one translated vector per column"
            );
        }
        prior = Some((bytes, allocations));
    }
    let mut sample = None;
    for count in [1000, 4000] {
        let source = written(&[CellKind::Number; 2], count);
        let before = dhat::HeapStats::get();
        let partial = WorkerTransfer::new(&mut store, &mut map)
            .pack(&source, 1.into(), &[1.into()])
            .expect("partial carry");
        let after = dhat::HeapStats::get();
        let delta = (
            after.total_blocks - before.total_blocks,
            after.total_bytes - before.total_bytes,
        );
        assert!(matches!(partial.columns[0].1, Payload::Constant(_)));
        if let (Payload::Cells(left), Payload::Cells(right)) =
            (&source.columns[1].1, &partial.columns[1].1)
        {
            assert!(
                std::sync::Arc::ptr_eq(left, right),
                "untouched column retains its input"
            );
        } else {
            panic!("original column representation lost");
        }
        assert_eq!(
            partial.cell(3.into(), 0.into()),
            u64::MAX.into(),
            "absent first slot"
        );
        assert_eq!(
            partial.cell(3.into(), 1.into()),
            3.into(),
            "second remains present"
        );
        if let Some(small) = sample {
            assert_eq!(delta, small, "per-column allocations");
        }
        sample = Some(delta);
    }
}

/// Run inside the allocation case's dedicated process and active DHAT profiler.
fn repeated_empty_transfers_allocate_nothing() {
    use ryo_table::{PackTables as _, PackedColumn};

    for width in [2, 256] {
        let kinds = vec![CellKind::Symbol; width];
        let source = rows(&kinds, &[]);
        let mut numbers = Numbers::default();
        let mut store = CountingStore::default();
        let mut transfer = WorkerTransfer::new(&mut store, &mut numbers);
        let before = dhat::HeapStats::get();
        for _ in 0..64 {
            let packed = transfer
                .pack(&source, 7.into(), &[])
                .expect("valid empty source");
            assert_eq!(usize::from(packed.rows()), 0);
            assert_eq!(usize::from(packed.width()), width);
            assert_eq!(packed.home, 0.into());
            assert!(std::sync::Arc::ptr_eq(&source.columns, &packed.columns));
        }
        let after = dhat::HeapStats::get();
        assert_eq!(after.total_blocks - before.total_blocks, 0);
        assert_eq!(after.total_bytes - before.total_bytes, 0);
        assert_eq!(
            transfer.pack(&source, 17.into(), &[]),
            Err(TableError::UnboundFile { file: 17.into() })
        );
        assert_eq!(numbers.files, 65);
        assert_eq!(numbers.words, 0);
        assert_eq!(store.blocks, 64);

        // The old per-column plan does allocate, even with this same allocation-free receiver.
        let before = dhat::HeapStats::get();
        let owned: Vec<_> = std::iter::repeat_n(u64::MAX.into(), width)
            .map(PackedColumn::Constant)
            .collect();
        let _packed = store
            .pack(&source, 0.into(), std::hint::black_box(owned))
            .expect("valid descriptors");
        let after = dhat::HeapStats::get();
        assert!(after.total_blocks > before.total_blocks);
        assert!(
            after.total_bytes - before.total_bytes
                >= (width * std::mem::size_of::<PackedColumn>()) as u64
        );
    }
}

/// Different source ids for the same path or spelling retain one destination id across packs.
pub(crate) fn repeated_paths_and_spellings_share_destination_ids(store: &mut CountingStore) {
    let schema = &[CellKind::File, CellKind::Symbol];
    let retained = [0, 1].map(ColumnNumber::from);
    let mut files = vec!["already.rs"];
    let mut words = vec!["existing"];
    for (paths, spellings, ids) in [
        (["new.rs", "already.rs"], ["fresh", "existing"], [0_u64, 1]),
        (["already.rs", "new.rs"], ["existing", "fresh"], [1, 0]),
    ] {
        let [new, existing] = ids;
        let source = rows(schema, &[&[new, new], &[existing, existing]]);
        let another = rows(schema, &[&[existing, existing], &[new, new]]);
        let mut mapper = NamedNumbers {
            paths: &paths,
            spellings: &spellings,
            files: &mut files,
            words: &mut words,
        };
        let mut transfer = WorkerTransfer::new(store, &mut mapper);
        let packed = transfer
            .pack(&source, existing.into(), &retained)
            .expect("first table");
        let second = transfer
            .pack(&another, existing.into(), &retained)
            .expect("second table from the same source");
        assert_rows(&second, &[&[0, 0], &[1, 1]]);
        assert_rows(&packed, &[&[1, 1], &[0, 0]]);
        assert_eq!(
            files,
            ["already.rs", "new.rs"],
            "one id for each destination path"
        );
        assert_eq!(
            words,
            ["existing", "fresh"],
            "one id for each destination spelling"
        );
    }
}

use std::collections::HashMap;

#[derive(Clone, Copy)]
enum AbsentWord {
    Missing,
    Known(CellWord),
}

struct TransferMapper<'s> {
    memo: &'s mut HashMap<CellWord, CellWord>,
    paths: &'s [String],
    source_words: &'s [String],
    files: &'s mut HashMap<String, CellWord>,
    words: &'s mut HashMap<String, CellWord>,
    source_absent: CellWord,
    destination_absent: AbsentWord,
}

impl CarryNumbers for TransferMapper<'_> {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        let path = usize::try_from(u64::from(file))
            .ok()
            .and_then(|i| self.paths.get(i))
            .ok_or(TableError::UnboundFile { file })?;
        if let Some(existing) = self.files.get(path) {
            return Ok(*existing);
        }
        let id = CellWord::from(
            u64::try_from(self.files.len()).map_err(|_| TableError::UnboundFile { file })?,
        );
        self.files.insert(path.clone(), id);
        Ok(id)
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        if word == self.source_absent {
            return match self.destination_absent {
                AbsentWord::Missing => Err(TableError::MissingPublicNull),
                AbsentWord::Known(word) => Ok(word),
            };
        }
        if let Some(id) = self.memo.get(&word) {
            return Ok(*id);
        }
        let text = usize::try_from(u64::from(word))
            .ok()
            .and_then(|i| self.source_words.get(i))
            .ok_or(TableError::UnboundWord { word })?;
        if let Some(existing) = self.words.get(text) {
            self.memo.insert(word, *existing);
            return Ok(*existing);
        }
        let id = CellWord::from(
            u64::try_from(self.words.len()).map_err(|_| TableError::UnboundWord { word })?,
        );
        self.words.insert(text.clone(), id);
        self.memo.insert(word, id);
        Ok(id)
    }
}

/// Finding 6: source absent, missing destination absent and unknown spelling are distinct (frontier.rs:370-389).
#[test]
fn handoff_errors() {
    let absent = CellWord::from(17);
    let mut mapper = TransferMapper {
        memo: &mut HashMap::from([(CellWord::from(0), CellWord::from(97))]),
        paths: &[],
        source_words: &["equal".into(), "equal".into()],
        files: &mut HashMap::new(),
        words: &mut HashMap::new(),
        source_absent: absent,
        destination_absent: AbsentWord::Missing,
    };
    assert_eq!(mapper.word(absent), Err(TableError::MissingPublicNull));
    assert_eq!(mapper.word(CellWord::from(0)), Ok(CellWord::from(97)));
    let ordinary = mapper.word(CellWord::from(1)).unwrap();
    assert_ne!(ordinary, CellWord::from(97));
    mapper.source_words = &[];
    assert_eq!(mapper.word(CellWord::from(1)), Ok(ordinary));
    let unknown = CellWord::from(13);
    assert_eq!(
        mapper.word(unknown),
        Err(TableError::UnboundWord { word: unknown })
    );
    mapper.destination_absent = AbsentWord::Known(CellWord::from(71));
    assert_eq!(mapper.word(absent), Ok(CellWord::from(71)));
}

#[test]
fn requested_columns_are_a_set_and_numbering_follows_source_order() {
    let source = rows(
        &[
            CellKind::Symbol,
            CellKind::File,
            CellKind::Symbol,
            CellKind::Symbol,
        ],
        &[&[1, 17, 0, 18]],
    );
    let mut store = CountingStore::default();
    let mut files = Vec::new();
    let mut words = Vec::new();
    let mut numbers = NamedNumbers {
        paths: &["only.rs"],
        spellings: &["a", "b"],
        files: &mut files,
        words: &mut words,
    };
    let requested = [2, u32::MAX, 2, 0, 0].map(ColumnNumber::from);
    let packed = WorkerTransfer::new(&mut store, &mut numbers)
        .pack(&source, 0.into(), &requested)
        .expect("only the requested source columns");
    assert_rows(&packed, &[&[0, u64::MAX, 1, u64::MAX]]);
    assert_eq!(words, ["b", "a"]);
    worker_transfer_fixture::assert_actual_descriptor_count(&mut store);
}
