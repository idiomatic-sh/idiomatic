//! Observe when blocks leave a source and when their translated tables become available.
use crate::worker_transfer::WorkerTransfer;
use crate::worker_transfer_fixture::NamedNumbers;
use crate::worker_transfer_fixture::{CountingStore, assert_rows, rows};
use ryo_table::{CellKind, ColumnNumber, TableError};
use std::cell::RefCell;

#[derive(Debug, PartialEq)]
enum Event {
    Requested(&'static str),
    Published(&'static str),
}

#[test]
fn a_source_publishes_each_block_before_polling_the_next() {
    let retained = [ColumnNumber::from(0)];
    let first = rows(&[CellKind::Symbol], &[&[1], &[0]]);
    let second = rows(&[CellKind::Symbol], &[&[0], &[2]]);
    let refused = rows(&[CellKind::Symbol], &[&[99]]);
    let mut store = CountingStore::default();
    let mut files = Vec::new();
    let mut words = Vec::new();
    let mut published = Vec::new();
    let events = RefCell::new(Vec::new());

    {
        let mut numbers = NamedNumbers {
            paths: &["source.rs"],
            spellings: &["alpha", "beta", "gamma"],
            files: &mut files,
            words: &mut words,
        };
        let mut transfer = WorkerTransfer::new(&mut store, &mut numbers);
        let blocks = [
            ("left", &first),
            ("right", &second),
            ("bad", &refused),
            ("tail", &first),
        ];
        let stream = blocks.into_iter().map(|(block, table)| {
            events.borrow_mut().push(Event::Requested(block));
            (block, table, retained.as_slice())
        });
        let result = transfer.carry(0.into(), stream, |block, table| {
            events.borrow_mut().push(Event::Published(block));
            published.push((block, table));
        });
        assert_eq!(result, Err(TableError::UnboundWord { word: 99.into() }));
    }

    assert_eq!(
        events.into_inner(),
        [
            Event::Requested("left"),
            Event::Published("left"),
            Event::Requested("right"),
            Event::Published("right"),
            Event::Requested("bad"),
        ]
    );
    assert_eq!(words, ["beta", "alpha", "gamma"]);
    assert_eq!(store.blocks, 2);
    let [(left, first_result), (right, second_result)] = published.as_slice() else {
        panic!("two published blocks");
    };
    assert_eq!((*left, *right), ("left", "right"));
    assert_rows(first_result, &[&[0], &[1]]);
    assert_rows(second_result, &[&[1], &[2]]);

    // Reuse the destination after refusal with a different source ordinal for gamma.
    let mut numbers = NamedNumbers {
        paths: &["another.rs"],
        spellings: &["gamma", "beta"],
        files: &mut files,
        words: &mut words,
    };
    let mut transfer = WorkerTransfer::new(&mut store, &mut numbers);
    transfer
        .carry(
            0.into(),
            [("next", &first, retained.as_slice())],
            |block, table| {
                assert_eq!(block, "next");
                assert_eq!(table.home, 1.into());
                assert_rows(&table, &[&[0], &[2]]);
            },
        )
        .expect("second source");
    assert_eq!(files, ["source.rs", "another.rs"]);
    assert_eq!(words, ["beta", "alpha", "gamma"]);
    assert_eq!(store.blocks, 3);
}
