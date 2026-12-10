//! Unit tests for file routing, overlay merging, shard packing, and pure `HostTables`.

use super::service::{build_request_hosts, file_weight, merge_overlays, pack_shards};
use super::types::{
    BindingCount, ByteLength, FileIndex, OverlayEntry, RouteFile, ShardBudget, ShardWeight,
    SourceText,
};
use crate::domain::admit::types::{HostCell, HostNumber, HostRelation, HostRow, HostText};
use ryo_engine::{ExecutablePermission, HostTables as _};
use ryo_language::FilePath;
use ryo_operators::HostedNumber;
use ryo_relations::{FileId, HostColumnName, HostKind, HostRelationName, HostedColumn};
use ryo_symbols::FrozenDictionary;
use ryo_symbols::intern::service::layer;
use ryo_table::CellWord;
use std::collections::BTreeMap;

#[cfg(test)]
#[path = "../../../tests/support/tables/fake.rs"]
pub(crate) mod fake_store;

/// Type alias reusing the shared test table writer to capture filled columns.
type CaptureSink = fake_store::TestWriter;

#[test]
fn file_weight_clamps_zeros_and_saturates_overflow() {
    assert_eq!(
        file_weight(ByteLength::from(0_u64), BindingCount::from(0_usize)),
        ShardWeight::from(1_u64),
        "zeros clamp to one"
    );
    assert_eq!(
        file_weight(ByteLength::from(100_u64), BindingCount::from(3_usize)),
        ShardWeight::from(300_u64),
        "length times distinct bindings"
    );
    assert_eq!(
        file_weight(ByteLength::from(u64::MAX), BindingCount::from(2_usize)),
        ShardWeight::from(u64::MAX),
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
            overlay_path: FilePath::from("b.txt".to_owned()),
            source: SourceText::from("v1"),
            permission: ExecutablePermission::NotExecutable,
        },
        OverlayEntry {
            overlay_path: FilePath::from("c.txt".to_owned()),
            source: SourceText::from("c1"),
            permission: ExecutablePermission::NotExecutable,
        },
    ];
    let beside = vec![OverlayEntry {
        overlay_path: FilePath::from("b.txt".to_owned()),
        source: SourceText::from("v2"),
        permission: ExecutablePermission::Executable,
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
            .map(|entry| (&entry.source, entry.permission)),
        Some((&SourceText::from("v2"), ExecutablePermission::Executable)),
        "beside overlay overrides earlier given overlay"
    );
}

#[test]
fn packs_shards_by_descending_weight_into_least_loaded_bins() {
    let files = vec![
        RouteFile {
            index: FileIndex::from(0_usize),
            length: ByteLength::from(10_u64),
            distinct_bindings: BindingCount::from(1_usize),
        },
        RouteFile {
            index: FileIndex::from(1_usize),
            length: ByteLength::from(50_u64),
            distinct_bindings: BindingCount::from(1_usize),
        },
        RouteFile {
            index: FileIndex::from(2_usize),
            length: ByteLength::from(40_u64),
            distinct_bindings: BindingCount::from(1_usize),
        },
        RouteFile {
            index: FileIndex::from(3_usize),
            length: ByteLength::from(30_u64),
            distinct_bindings: BindingCount::from(1_usize),
        },
    ];
    let shards = pack_shards(&files, ShardBudget::from(2_usize));
    assert_eq!(shards.len(), 2_usize, "two workers produce two shards");
    assert_eq!(
        shards
            .first()
            .map(|shard| (&shard.files, shard.total_weight)),
        Some((
            &vec![FileIndex::from(1_usize), FileIndex::from(0_usize)],
            ShardWeight::from(60_u64)
        )),
        "heaviest item plus smallest item balance bin 0"
    );
    assert_eq!(
        shards
            .get(1_usize)
            .map(|shard| (&shard.files, shard.total_weight)),
        Some((
            &vec![FileIndex::from(2_usize), FileIndex::from(3_usize)],
            ShardWeight::from(70_u64)
        )),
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
            rows: vec![
                HostRow {
                    cells: vec![
                        HostCell::File(FilePath::from("x.txt".to_owned())),
                        HostCell::Number(HostNumber::from(-5_i64)),
                        HostCell::Text(HostText::from("alpha")),
                    ],
                },
                HostRow {
                    cells: vec![
                        HostCell::File(FilePath::from("missing.txt".to_owned())),
                        HostCell::Number(HostNumber::from(-1_i64)),
                        HostCell::Text(HostText::from("beta")),
                    ],
                },
            ],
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
            .first()
            .and_then(|col| col.get(1_usize))
            .copied(),
        Some(CellWord::from(u64::from(u32::MAX))),
        "unmapped file path resolves to NO_FILE sentinel"
    );
    assert_eq!(
        sink.columns
            .get(1_usize)
            .and_then(|col| col.first())
            .copied(),
        Some(CellWord::from((-5_i64).cast_unsigned())),
        "signed number encodes verbatim"
    );
    assert_eq!(
        sink.columns
            .get(1_usize)
            .and_then(|col| col.get(1_usize))
            .copied(),
        Some(CellWord::from((-1_i64).cast_unsigned())),
        "signed number -1 encodes verbatim as u64::MAX without confusion"
    );
}
