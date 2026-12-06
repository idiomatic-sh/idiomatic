//! Exercises handoff behavior through the table ports.
use crate::blocks;
use crate::support::tables::builder::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::{
    CarryNumbers, CellKind, CellWord, ColumnNumber, StoredRead as _, TableError, Tables as _,
};

pub(super) fn a_packed_table_reads_as_its_table() {
    let _profile = dhat::Profiler::builder().testing().build();
    fn send_sync_static<T>(_: &T)
    where
        T: Send + Sync + 'static,
    {
    }
    let mut store = CountingStore::default();
    let schema = shape(&[
        CellKind::File,
        CellKind::Node,
        CellKind::Symbol,
        CellKind::Number,
    ]);
    let table = rows(
        &mut store,
        &schema,
        &[&[1, 7, 3, 18], &[2, u64::MAX, u64::MAX, 15]],
    );
    let mut map = Numbers::default();
    let packed = store
        .pack(
            &table,
            1.into(),
            &[0, 1, 2].map(ColumnNumber::from),
            &mut map,
        )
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
    let empty = written(&mut store, &schema, 0);
    let _empty = store
        .pack(&empty, 1.into(), &[], &mut map)
        .expect("empty carry");
    assert_eq!(map.files, 3, "empty carry visits home");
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
        let source = rows(&mut store, &shape(&[kind]), &[&[raw]]);
        assert_eq!(
            store
                .pack(&source, 0.into(), &[0.into()], &mut map)
                .expect_err("mapper refuses"),
            err,
            "first refusal"
        );
    }
    repeated_paths_and_spellings_share_destination_ids(&mut store);
    let mut sample = None;
    for count in [1000, 4000] {
        let source = written(&mut store, &shape(&[CellKind::Number; 2]), count);
        let before = blocks();
        let partial = store
            .pack(&source, 1.into(), &[1.into()], &mut map)
            .expect("partial carry");
        let delta = blocks() - before;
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

/// A handover borrows a new source dictionary on every pack and retains its destination dictionary.
pub(crate) struct NamedNumbers<'a> {
    /// Source file paths in local ordinal order.
    paths: &'a [&'static str],
    /// Source symbol spellings in local ordinal order.
    spellings: &'a [&'static str],
    /// Paths already admitted in destination order.
    pub(crate) files: &'a mut Vec<&'static str>,
    /// Symbols already admitted in destination order.
    pub(crate) words: &'a mut Vec<&'static str>,
}

impl NamedNumbers<'_> {
    /// Resolve the source ordinal by name and reuse the first destination id.
    fn intern(
        id: CellWord,
        source: &[&'static str],
        destination: &mut Vec<&'static str>,
    ) -> Option<CellWord> {
        let name = *source.get(usize::try_from(u64::from(id)).ok()?)?;
        let ordinal = destination
            .iter()
            .position(|&entry| entry == name)
            .unwrap_or_else(|| {
                let ordinal = destination.len();
                destination.push(name);
                ordinal
            });
        Some(u64::try_from(ordinal).ok()?.into())
    }
}
impl CarryNumbers for NamedNumbers<'_> {
    fn file(&mut self, file: CellWord) -> Result<CellWord, TableError> {
        Self::intern(file, self.paths, self.files).ok_or(TableError::UnboundFile { file })
    }
    fn word(&mut self, word: CellWord) -> Result<CellWord, TableError> {
        Self::intern(word, self.spellings, self.words).ok_or(TableError::UnboundWord { word })
    }
}

/// Different source ids for the same path or spelling retain one destination id across packs.
pub(crate) fn repeated_paths_and_spellings_share_destination_ids(store: &mut CountingStore) {
    let schema = shape(&[CellKind::File, CellKind::Symbol]);
    let retained = [0, 1].map(ColumnNumber::from);
    let mut files = vec!["already.rs"];
    let mut words = vec!["existing"];
    for (paths, spellings, ids) in [
        (["new.rs", "already.rs"], ["fresh", "existing"], [0_u64, 1]),
        (["already.rs", "new.rs"], ["existing", "fresh"], [1, 0]),
    ] {
        let [new, existing] = ids;
        let source = rows(store, &schema, &[&[new, new], &[existing, existing]]);
        let packed = store
            .pack(
                &source,
                existing.into(),
                &retained,
                &mut NamedNumbers {
                    paths: &paths,
                    spellings: &spellings,
                    files: &mut files,
                    words: &mut words,
                },
            )
            .expect("pack with this source dictionary");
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
