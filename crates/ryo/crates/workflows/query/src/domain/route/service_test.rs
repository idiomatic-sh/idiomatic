//! Unit tests for file routing, overlay merging, shard packing, and pure `HostTables`.

use super::service::{build_request_hosts, file_weight, merge_overlays, pack_shards};
use super::types::{OverlayEntry, RouteFile, SourceText};
use crate::domain::admit::types::{HostCell, HostNumber, HostRelation, HostRow, HostText};
use ryo_engine::{ExecutablePermission, HostTables as _};
use ryo_language::FilePath;
use ryo_operators::HostedNumber;
use ryo_relations::{FileId, HostColumnName, HostKind, HostRelationName, HostedColumn};
use ryo_symbols::FrozenDictionary;
use ryo_symbols::intern::service::layer;
use ryo_table::{CellWord, TableFill};
use std::collections::BTreeMap;

/// Minimal sink capturing filled columns for unit verification.
#[derive(Default)]
struct CaptureSink {
    /// Captured column buffers in order.
    columns: Vec<Vec<CellWord>>,
}

impl TableFill for CaptureSink {
    fn take(&mut self) -> Vec<CellWord> {
        Vec::new()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
    }
}

#[test]
fn file_weight_clamps_zeros_and_saturates_overflow() {
    assert_eq!(file_weight(0_u64, 0_usize), 1_u64, "zeros clamp to one");
    assert_eq!(
        file_weight(100_u64, 3_usize),
        300_u64,
        "length times distinct bindings"
    );
    assert_eq!(
        file_weight(u64::MAX, 2_usize),
        u64::MAX,
        "multiplication saturates cleanly"
    );
}

#[test]
fn merges_overlays_preserving_base_order_and_last_writer_wins() {
    let base = vec![
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let given = vec![
        OverlayEntry {
            path: FilePath::from("b.txt".to_owned()),
            text: SourceText::from("v1"),
            executable: ExecutablePermission::NotExecutable,
        },
        OverlayEntry {
            path: FilePath::from("c.txt".to_owned()),
            text: SourceText::from("c1"),
            executable: ExecutablePermission::NotExecutable,
        },
    ];
    let beside = vec![OverlayEntry {
        path: FilePath::from("b.txt".to_owned()),
        text: SourceText::from("v2"),
        executable: ExecutablePermission::Executable,
    }];

    let merged = merge_overlays(&base, &given, &beside);
    assert_eq!(
        merged.paths,
        vec![
            FilePath::from("a.txt".to_owned()),
            FilePath::from("b.txt".to_owned()),
            FilePath::from("c.txt".to_owned()),
        ],
        "base paths stay in place and overlay-only paths append"
    );
    assert_eq!(
        merged
            .effective
            .get(&FilePath::from("b.txt".to_owned()))
            .map(|entry| (&entry.text, entry.executable)),
        Some((&SourceText::from("v2"), ExecutablePermission::Executable)),
        "beside overlay overrides earlier given overlay"
    );
}

#[test]
fn packs_shards_by_descending_weight_into_least_loaded_bins() {
    let files = vec![
        RouteFile {
            index: 0_usize,
            length: 10_u64,
            distinct_bindings: 1_usize,
        },
        RouteFile {
            index: 1_usize,
            length: 50_u64,
            distinct_bindings: 1_usize,
        },
        RouteFile {
            index: 2_usize,
            length: 40_u64,
            distinct_bindings: 1_usize,
        },
        RouteFile {
            index: 3_usize,
            length: 30_u64,
            distinct_bindings: 1_usize,
        },
    ];
    let shards = pack_shards(&files, 2_usize);
    assert_eq!(shards.len(), 2_usize, "two workers produce two shards");
    assert_eq!(
        shards
            .first()
            .map(|shard| (&shard.files, shard.total_weight)),
        Some((&vec![1_usize, 0_usize], 60_u64)),
        "heaviest item plus smallest item balance bin 0"
    );
    assert_eq!(
        shards
            .get(1_usize)
            .map(|shard| (&shard.files, shard.total_weight)),
        Some((&vec![2_usize, 3_usize], 70_u64)),
        "second and third heaviest balance bin 1"
    );
}

#[test]
fn request_hosts_fills_file_number_and_text_columns() {
    let mut path_index = BTreeMap::new();
    let _prev = path_index.insert(FilePath::from("x.txt".to_owned()), FileId::from(4_u32));
    let hosts = build_request_hosts(
        vec![HostRelation {
            name: HostRelationName::from("meta".to_owned()),
            columns: vec![
                HostedColumn {
                    name: HostColumnName::from("file".to_owned()),
                    kind: HostKind::File,
                },
                HostedColumn {
                    name: HostColumnName::from("num".to_owned()),
                    kind: HostKind::Number,
                },
                HostedColumn {
                    name: HostColumnName::from("label".to_owned()),
                    kind: HostKind::Text,
                },
            ],
            rows: vec![HostRow {
                cells: vec![
                    HostCell::File(FilePath::from("x.txt".to_owned())),
                    HostCell::Number(HostNumber::from(-5_i64)),
                    HostCell::Text(HostText::from("alpha")),
                ],
            }],
        }],
        path_index,
    );
    assert_eq!(hosts.shapes().len(), 1_usize, "one host shape built");

    let mut dict = layer(&FrozenDictionary::default());
    let mut sink = CaptureSink::default();
    let res = hosts.fill(HostedNumber::from(0_u32), &mut dict, &mut sink);
    assert!(res.is_ok(), "host table fill must succeed");
    assert_eq!(sink.columns.len(), 3_usize, "three columns filled");
    assert_eq!(
        sink.columns.first().and_then(|col| col.first()).copied(),
        Some(CellWord::from(4_u64)),
        "file path resolves to mapped FileId"
    );
    assert_eq!(
        sink.columns
            .get(1_usize)
            .and_then(|col| col.first())
            .copied(),
        Some(CellWord::from((-5_i64).cast_unsigned())),
        "signed number encodes verbatim"
    );
}
