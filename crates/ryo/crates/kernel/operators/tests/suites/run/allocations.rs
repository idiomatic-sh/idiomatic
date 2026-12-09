//! Original bounded workloads and controls measured on the actual prepared worker.
use crate::graph_allocations::{graph, seeded_closure};
use crate::row_allocations::{all_emitted, intervals, keyed, name, sets, shape};
use crate::{builder, tables::TestTable};
use instrumentation::Off;
use ryo_operators as ops;
use ryo_table::{CellKind, Shape, ShapeColumn};
use std::io::Write as _;

/// The global DHAT allocator admits exactly one live sampling session per process.
static SESSION: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn allocations_independent_of_cell_count() {
    type Price = fn(usize, bool) -> u64;
    let _guard = SESSION.lock().expect("completed previous allocation case");
    let _session = dhat::Profiler::builder().testing().build();
    let measurements: [(&str, Price); 3] = [
        ("two keyed selects", keyed),
        ("union, intersection and project", sets),
        ("span bounds and between", intervals),
    ];
    for (name, measure) in measurements {
        let blocks = [256, 1024, 1_000, 100_000].map(|size| measure(size, false));
        let [small, large, thousand, hundred_thousand] = blocks;
        writeln!(
            std::io::stderr().lock(),
            "{name} warm blocks {small} {large} {thousand} {hundred_thousand}"
        )
        .unwrap();
        assert_eq!(blocks, [blocks[0]; 4], "{name}");
    }
    let growing_sets = [1_000, 100_000].map(|size| sets(size, true));
    let growing_words = [1_000, 100_000].map(|size| intervals(size, true));
    writeln!(
        std::io::stderr().lock(),
        "uncollapsed sets {} {}, preinterned words {} {}",
        growing_sets[0],
        growing_sets[1],
        growing_words[0],
        growing_words[1]
    )
    .unwrap();
    assert!(
        growing_sets[1] > growing_sets[0],
        "more distinct rows require more storage"
    );
    // The four original input spellings are already interned. A reusable word buffer
    // emits all N tuples without increasing allocator calls for those existing IDs.
    // The uncollapsed distinct-row and protected-closure controls above/below
    // independently exercise growing allocations on the same worker.
    assert_eq!(growing_words[0], growing_words[1], "preinterned words");
    let answering = [1_000, 100_000].map(|size| keyed(size, true));
    writeln!(
        std::io::stderr().lock(),
        "two shared selects with growing answers {} {}",
        answering[0],
        answering[1]
    )
    .unwrap();
}
#[test]
fn allocations_do_not_grow_with_rows_or_the_graph() {
    let _guard = SESSION.lock().expect("completed previous allocation case");
    let _session = dhat::Profiler::builder().testing().build();
    let seeded = [100, 10_000].map(|chains| seeded_closure(chains, false));
    let whole = [100, 10_000].map(|chains| seeded_closure(chains, true));
    writeln!(
        std::io::stderr().lock(),
        "seeded closure warm {} {}, whole closure {} {}",
        seeded[0],
        seeded[1],
        whole[0],
        whole[1]
    )
    .unwrap();
    assert_eq!(
        seeded[0], seeded[1],
        "seeded lookups retain a fixed allocation count"
    );
    assert!(
        whole[1] > whole[0],
        "fully materialized closure grows with chain count"
    );
    let graphs = graph();
    for (name, [cold, warm]) in graphs {
        writeln!(std::io::stderr().lock(), "{name} cold {cold}, warm {warm}").unwrap();
        assert!(cold > 0, "{name} cold control");
        assert_eq!(warm, 0, "{name} warm");
    }
}

/// When the same seven groups grow from 1,000 to 100,000 rows neither the output reservation
/// nor the owning index depends on the number of source rows.
#[test]
fn groups_hold_no_cell() {
    let _guard = SESSION.lock().expect("completed previous allocation case");
    let _session = dhat::Profiler::builder().testing().build();
    let measure = |size: usize, distinct: bool| {
        let shape = shape(&["first", "second", "third"]);
        let key_rows = (0..size)
            .map(|n| {
                let group = u64::try_from(n % 7).unwrap();
                [group + 20, group + 10, group]
            })
            .collect::<Vec<_>>();
        let table = TestTable::from_rows(
            &shape,
            &key_rows.iter().map(<[_; 3]>::as_slice).collect::<Vec<_>>(),
        );
        let call = ops::OperatorCall::GroupCount(ops::GroupCountArguments {
            from: 0.into(),
            keys: vec![name("first"), name("second"), name("third")],
            count: name("total"),
            distinct: if distinct {
                ops::CountedRows::Distinct(name("second"))
            } else {
                ops::CountedRows::Every
            },
        });
        let mut work = builder::restore(
            &call,
            [ops::PlanInput::Relation(0.into())],
            &[shape],
            vec![table],
            Off,
        )
        .unwrap();
        all_emitted(&mut work, &[7], |_, output| {
            let expected = (0..7)
                .map(|n| {
                    let key = u64::try_from(n).unwrap();
                    vec![
                        key + 20,
                        key + 10,
                        key,
                        if distinct {
                            1
                        } else {
                            u64::try_from((size + 6 - n) / 7).unwrap()
                        },
                    ]
                })
                .collect::<Vec<_>>();
            assert_eq!(
                output.rows_as_words(),
                expected,
                "all keys, including counts, are preserved"
            );
        })
    };
    for distinct in [false, true] {
        let prices = [1_000, 100_000].map(|size| measure(size, distinct));
        let [(small_blocks, small_bytes), (large_blocks, large_bytes)] = prices;
        writeln!(std::io::stderr().lock(),"three columns, 7 groups, distinct={distinct}, 1000/100000 warm {small_blocks} blocks {small_bytes} bytes / {large_blocks} blocks {large_bytes} bytes").unwrap();
        assert_eq!(
            prices[0], prices[1],
            "a fixed group count preserves the byte and block budgets"
        );
    }
}

#[test]
fn capturing_two_groups_does_not_copy_the_resident_vocabulary() {
    use ryo_symbols::Intern as _;
    let _guard = SESSION.lock().expect("completed previous allocation case");
    let schema: Shape = vec![ShapeColumn {
        name: name("path"),
        kind: CellKind::Symbol,
    }]
    .into();
    let resident = vec![b'r'; 1024 * 1024];
    let mut dictionary =
        ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let _held = dictionary.reserve(resident.as_slice().into());
    let values = ["django/é/γ.rs", "django/β/δ.rs", "django/é/γ.rs"].map(|spelling| {
        [u64::from(u32::from(
            dictionary.intern(spelling.as_bytes().into()),
        ))]
    });
    let input = TestTable::from_rows(&schema, &values.each_ref().map(<[_; 1]>::as_slice));
    let op = ops::OperatorCall::Capture(ops::CaptureArguments {
        from: 0.into(),
        path: name("path"),
        pattern: "django/{a}/{b}.rs".to_owned().into(),
        captures: vec![name("a"), name("b")],
        separator: ops::CaptureSeparator::Written("/".to_owned().into()),
    });
    let mut work = builder::using_dictionary(
        &[(&op, &[ops::PlanInput::Relation(0.into())])],
        &[schema],
        vec![input],
        Off,
        dictionary,
    )
    .unwrap();
    let _session = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get();
    let result = builder::execute(&mut work).unwrap();
    let after = dhat::HeapStats::get();
    let allocated = after.total_bytes - before.total_bytes;
    let ops::NodeTable::Materialized(table) = result else {
        panic!("expected capture rows")
    };
    assert_eq!(
        table.rows_as_words().len(),
        3,
        "three source names have two matching captures each"
    );
    assert!(
        allocated < u64::try_from(resident.len()).unwrap(),
        "a {}-byte resident spelling cannot have been copied within {allocated} allocated bytes",
        resident.len()
    );
    let retained = after.curr_bytes.saturating_sub(before.curr_bytes);
    assert!(
        retained < resident.len(),
        "a {}-byte resident spelling cannot be retained within {retained} live bytes",
        resident.len()
    );
    writeln!(
        std::io::stderr().lock(),
        "resident capture: {allocated} allocated bytes, {} unrelated resident bytes",
        resident.len()
    )
    .unwrap();
}
