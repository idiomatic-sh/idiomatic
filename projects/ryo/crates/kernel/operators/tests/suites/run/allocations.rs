//! Original bounded workloads and controls measured on the actual prepared worker.
use crate::graph_allocations::{graph, seeded_closure};
use crate::row_allocations::{all_emitted, intervals, keyed, name, sets, shape};
use crate::{builder, tables::TestTable};
use instrumentation::Off;
use ryo_operators as ops;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};
use std::io::Write as _;

#[test]
fn allocations_independent_of_cell_count() {
    type Price = fn(usize, bool) -> u64;
    if !crate::isolated(concat!(
        module_path!(),
        "::allocations_independent_of_cell_count"
    )) {
        return;
    }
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
    if !crate::isolated(concat!(
        module_path!(),
        "::allocations_do_not_grow_with_rows_or_the_graph"
    )) {
        return;
    }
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
    if !crate::isolated(concat!(module_path!(), "::groups_hold_no_cell")) {
        return;
    }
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
            builder::empty_tree(),
            ryo_symbols::factory::new(Off),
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
    use ryo_symbols::intern::interface::InternServicePort as _;
    if !crate::isolated(concat!(
        module_path!(),
        "::capturing_two_groups_does_not_copy_the_resident_vocabulary"
    )) {
        return;
    }

    let fixture_words = ryo_symbols::factory::new(Off);
    let schema: Shape = vec![ShapeColumn {
        name: name("path"),
        kind: CellKind::Symbol,
    }]
    .into();
    let resident = vec![b'r'; 1024 * 1024];
    let mut dictionary =
        fixture_words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let _held = fixture_words.reserve(&mut dictionary, resident.as_slice().into());
    let values = ["django/é/γ.rs", "django/β/δ.rs", "django/é/γ.rs"].map(|spelling| {
        [u64::from(u32::from(
            fixture_words.intern(&mut dictionary, spelling.as_bytes().into()),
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
        builder::empty_tree(),
        ryo_symbols::factory::new(Off),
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

/// Heap allocation metrics captured over one isolated operator execution window.
struct ScaleMetrics {
    /// Peak live bytes allocated during execution.
    max_bytes: usize,
    /// Total bytes allocated during execution.
    total_bytes: u64,
    /// Total heap blocks allocated during execution.
    total_blocks: u64,
}

/// Build an emitted `Work<Off,impl ryo_tree::tree_read::interface::TreeReadServicePort,impl ryo_symbols::intern::interface::InternServicePort, impl ryo_operators::prefix::interface::PrefixServicePort>` graph with explicit `preparing::emit` so `EmissionMode::Declared`
/// enables `MultiplicityBlindness::Blind` and static `HeavyPartition` pushdown precomputation.
fn build_declared_work<'plan>(
    steps: &[(&'plan ops::OperatorCall, &'plan [ops::PlanInput<'plan>])],
    shapes: &[Shape],
    tables: Vec<TestTable>,
    dictionary: ryo_symbols::intern::types::Dictionary,
) -> builder::Work<
    Off,
    impl ryo_tree::tree_read::interface::TreeReadServicePort + use<>,
    impl ryo_symbols::intern::interface::InternServicePort + use<>,
    impl ryo_operators::prefix::interface::PrefixServicePort + use<>,
> {
    use ops::{Prepare as _, prepare::service as preparing, run::service as running};
    let mut logical = preparing::logical_program();
    for (index, table_shape) in shapes.iter().enumerate() {
        preparing::input(
            &mut logical,
            ops::PlanInput::Relation(u32::try_from(index).unwrap().into()),
            table_shape.clone(),
        );
    }
    for (_, inputs) in steps {
        for &source in *inputs {
            if let ops::PlanInput::Catalog { input, .. } = source {
                let idx = usize::try_from(u32::from(input)).unwrap();
                preparing::input(&mut logical, source, shapes[idx].clone());
            }
        }
    }
    let mut last_node = ops::PlanNodeId::from(0_u32);
    for &(call, inputs) in steps {
        last_node = preparing::node(
            &mut logical,
            ops::LogicalNode {
                call,
                inputs: ops::PlanInputList(inputs),
                scope: ops::StepScope::PerFile,
            },
        );
    }
    preparing::emit(&mut logical, 0_u32.into(), last_node, 0_u32.into());
    let mut context = builder::Context {
        dictionaries: ryo_symbols::factory::new(Off),
        rendered: std::collections::BTreeMap::new(),
        dictionary,
        bytes: b"fixture text".to_vec(),
    };
    let kernels = builder::kernels(ryo_symbols::factory::new(Off), Off);
    let plan = preparing::PrepareService::new(kernels.clone(), ryo_symbols::factory::new(Off), Off)
        .prepare(&logical, &[], ops::Resources::symbols(&mut context))
        .expect("declared allocation graph prepares cleanly");
    builder::Work {
        driver: running::RunService::new(
            kernels,
            ops::StopsService::new(
                ryo_operators::FunctionItems::all(),
                builder::prefix(Off, &builder::empty_tree()),
                Off,
            ),
            Off,
        ),
        plan,
        worker: ops::FileBuffers::from(crate::tables::Store::<false>::default()),
        input: builder::Inputs {
            tables,
            hosted: Vec::new(),
            closed: false,
            file: 0_u64.into(),
            fail_next_fill: false,
            tree: builder::empty_tree(),
            grammar_kinds: TestTable::vocabulary([]),
            grammar_fields: TestTable::vocabulary([]),
            text_policy: Vec::new(),
            extent: ops::NativeExtent::Filled,
        },
        context,
        node: last_node,
    }
}

/// Measure one cold execution window (peak bytes, total bytes, total blocks) and verify warm zero-leak
/// inside the same `dhat::Profiler` session so pooled buffer replacements track frees accurately.
fn measure_declared_run(
    work: &mut builder::Work<
        Off,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
    expected_rows: usize,
) -> ScaleMetrics {
    use ryo_table::stored_read::interface::StoredReadServicePort as _;
    let _profiler = dhat::Profiler::builder().testing().build();
    let cold_before = dhat::HeapStats::get();
    let cold_rows = match builder::execute(work).expect("cold operator execution succeeds") {
        ops::NodeTable::Materialized(table) => usize::from(table.reader().rows()),
        ops::NodeTable::Empty => 0_usize,
        ops::NodeTable::Absent => panic!("emitted node did not execute"),
    };
    let cold_mid = dhat::HeapStats::get();
    assert_eq!(cold_rows, expected_rows, "cold output row count mismatch");
    ops::run::service::ended(&mut work.worker);
    let cold = ScaleMetrics {
        max_bytes: cold_mid.max_bytes,
        total_bytes: cold_mid.total_bytes - cold_before.total_bytes,
        total_blocks: cold_mid.total_blocks - cold_before.total_blocks,
    };

    // Warm round 1 primes Store's free-list pool; warm round 2 must retain zero additional heap bytes.
    for round in 0_u8..2_u8 {
        let warm_before = dhat::HeapStats::get();
        let warm_rows = match builder::execute(work).expect("warm operator execution succeeds") {
            ops::NodeTable::Materialized(table) => usize::from(table.reader().rows()),
            ops::NodeTable::Empty => 0_usize,
            ops::NodeTable::Absent => panic!("emitted node did not execute on warm round"),
        };
        assert_eq!(warm_rows, expected_rows, "warm output row count mismatch");
        ops::run::service::ended(&mut work.worker);
        let warm_after = dhat::HeapStats::get();
        if round == 1 {
            assert_eq!(
                warm_after.curr_bytes, warm_before.curr_bytes,
                "steady-state warm execution after ended() leaked retained heap bytes: before={} after={}",
                warm_before.curr_bytes, warm_after.curr_bytes
            );
        }
    }
    cold
}

/// Log and assert sub-quadratic (`<= limit_x`) `N -> 4N` scaling across peak bytes, total bytes, and blocks.
fn assert_linear_scaling(
    label: &str,
    small_n: usize,
    quad_n: usize,
    small: &ScaleMetrics,
    quad: &ScaleMetrics,
    limit_x: usize,
) {
    let limit_u64 = u64::try_from(limit_x).expect("limit fits in u64");
    assert!(
        small.max_bytes > 0 && small.total_bytes > 0 && small.total_blocks > 0,
        "{label}: expected measurable cold allocations at N={small_n}"
    );
    assert!(
        quad.max_bytes <= small.max_bytes * limit_x,
        "{label}: max_bytes grew super-linearly from N={small_n} ({}) to 4N={quad_n} ({})",
        small.max_bytes,
        quad.max_bytes
    );
    assert!(
        quad.total_bytes <= small.total_bytes * limit_u64,
        "{label}: total_bytes grew super-linearly from N={small_n} ({}) to 4N={quad_n} ({})",
        small.total_bytes,
        quad.total_bytes
    );
    assert!(
        quad.total_blocks <= small.total_blocks * limit_u64,
        "{label}: total_blocks grew super-linearly from N={small_n} ({}) to 4N={quad_n} ({})",
        small.total_blocks,
        quad.total_blocks
    );
    let max_pct = quad.max_bytes.saturating_mul(100) / small.max_bytes;
    let bytes_pct = quad.total_bytes.saturating_mul(100) / small.total_bytes;
    let blocks_pct = quad.total_blocks.saturating_mul(100) / small.total_blocks;
    writeln!(
        std::io::stderr().lock(),
        "{label} N={small_n}->4N={quad_n}: max_bytes {} -> {} ({}.{:02}x), total_bytes {} -> {} ({}.{:02}x), blocks {} -> {} ({}.{:02}x)",
        small.max_bytes,
        quad.max_bytes,
        max_pct / 100,
        max_pct % 100,
        small.total_bytes,
        quad.total_bytes,
        bytes_pct / 100,
        bytes_pct % 100,
        small.total_blocks,
        quad.total_blocks,
        blocks_pct / 100,
        blocks_pct % 100,
    )
    .expect("write scaling report");
}

/// Build an `ExpressionColumn` helper for scaling fixtures.
fn expr_col(alias: ops::SourceAlias, col: &str) -> ops::PlanExpression {
    ops::PlanExpression::Column(ops::ExpressionColumn {
        alias,
        column: name(col),
    })
}

/// Skewed multi-key `Antijoin` (`col 0 = constant`, `col 1..2 = N` distinct values; `N = 200` vs `4N = 800`):
/// proves linear DHAT heap allocation scaling and zero steady-state warm leak under the composite-hash
/// fallback path (paired with `antijoin::item_test::skewed_multikey_antijoin_probes_trigger_composite_fallback_n_vs_4n`
/// proving bounded O(1) postings probes instead of O(N^2) bucket scans).
#[test]
fn skewed_multikey_antijoin_scales_linearly_n_vs_4n() {
    if !crate::isolated(concat!(
        module_path!(),
        "::skewed_multikey_antijoin_scales_linearly_n_vs_4n"
    )) {
        return;
    }
    let schema = Shape::from(vec![
        ShapeColumn {
            name: name("grp"),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: name("item"),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: name("tag"),
            kind: CellKind::Number,
        },
    ]);
    let run_size = |count: usize| -> ScaleMetrics {
        let left_rows: Vec<[u64; 3]> = (0..count)
            .map(|idx| {
                let num = u64::try_from(idx).unwrap();
                [7_u64, num, num * 3]
            })
            .collect();
        let right_rows: Vec<[u64; 3]> = (0..count)
            .map(|idx| {
                let num = u64::try_from(idx).unwrap();
                let item = if idx % 2 == 0 { num } else { num + 10_000 };
                [7_u64, item, num * 3]
            })
            .collect();
        let left_tbl = TestTable::from_rows(
            &schema,
            &left_rows
                .iter()
                .map(<[u64; 3]>::as_slice)
                .collect::<Vec<_>>(),
        );
        let right_tbl = TestTable::from_rows(
            &schema,
            &right_rows
                .iter()
                .map(<[u64; 3]>::as_slice)
                .collect::<Vec<_>>(),
        );
        let keys = vec![name("grp"), name("item"), name("tag")];
        let anti = ops::OperatorCall::Antijoin(ops::AntijoinArguments {
            left: 0_usize.into(),
            right: 1_usize.into(),
            left_on: keys.clone(),
            right_on: keys,
        });
        let inputs = [
            ops::PlanInput::Relation(0_u32.into()),
            ops::PlanInput::Relation(1_u32.into()),
        ];
        let dict = ryo_symbols::factory::new(Off)
            .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
        let mut work = build_declared_work(
            &[(&anti, &inputs)],
            &[schema.clone(), schema.clone()],
            vec![left_tbl, right_tbl],
            dict,
        );
        measure_declared_run(&mut work, count / 2)
    };
    let small = run_size(200);
    let quad = run_size(800);
    assert_linear_scaling("skewed_multikey_antijoin", 200, 800, &small, &quad, 6);
}

/// Build the two-source equijoin `Select` calls for the blind key-dropping scaling workload.
fn blind_select_operators() -> (ops::OperatorCall, ops::OperatorCall) {
    let alias_p = ops::SourceAlias::Written("p".to_owned().into());
    let alias_c = ops::SourceAlias::Written("c".to_owned().into());
    let step1_cond = ops::PlanExpression::Compare(ops::RowComparison {
        comparator: ops::Comparator::Equal,
        left: Box::new(expr_col(alias_p.clone(), "parent")),
        right: Box::new(expr_col(alias_c.clone(), "parent")),
    });
    let drop_witness_join = ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![
            ops::SelectSource {
                step: 0_usize.into(),
                alias: alias_p,
            },
            ops::SelectSource {
                step: 1_usize.into(),
                alias: alias_c.clone(),
            },
        ],
        columns: ops::SelectedColumns::Items(
            vec![
                ops::SelectItem {
                    name: name("parent"),
                    value: expr_col(alias_c.clone(), "parent"),
                },
                ops::SelectItem {
                    name: name("kind"),
                    value: expr_col(alias_c, "kind"),
                },
            ]
            .into(),
        ),
        condition: ops::RowCondition::Tested(step1_cond.into()),
        probe: ops::ProbeMark::Unmarked,
        count: ops::CountMark::Unmarked,
    });
    let alias_pk = ops::SourceAlias::Written("pk".to_owned().into());
    let alias_c2 = ops::SourceAlias::Written("c2".to_owned().into());
    let step2_cond = ops::PlanExpression::Compare(ops::RowComparison {
        comparator: ops::Comparator::Equal,
        left: Box::new(expr_col(alias_pk.clone(), "parent")),
        right: Box::new(expr_col(alias_c2.clone(), "parent")),
    });
    let rejoin_children = ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![
            ops::SelectSource {
                step: 0_usize.into(),
                alias: alias_pk.clone(),
            },
            ops::SelectSource {
                step: 1_usize.into(),
                alias: alias_c2.clone(),
            },
        ],
        columns: ops::SelectedColumns::Items(
            vec![
                ops::SelectItem {
                    name: name("parent"),
                    value: expr_col(alias_pk.clone(), "parent"),
                },
                ops::SelectItem {
                    name: name("kind"),
                    value: expr_col(alias_pk, "kind"),
                },
                ops::SelectItem {
                    name: name("child"),
                    value: expr_col(alias_c2, "child"),
                },
            ]
            .into(),
        ),
        condition: ops::RowCondition::Tested(step2_cond.into()),
        probe: ops::ProbeMark::Unmarked,
        count: ops::CountMark::Unmarked,
    });
    (drop_witness_join, rejoin_children)
}

/// High-fanout key-dropping 2-source `Select` under `MultiplicityView::Blind`
/// (1 parent x `N` children projected down to `(parent, kind)` joined to children; `N = 100` vs `4N = 400`):
/// guarantees dedup prevents quadratic blowup.
#[test]
fn blind_key_dropping_select_scales_linearly_n_vs_4n() {
    use ryo_symbols::intern::interface::InternServicePort as _;
    if !crate::isolated(concat!(
        module_path!(),
        "::blind_key_dropping_select_scales_linearly_n_vs_4n"
    )) {
        return;
    }

    let fixture_words = ryo_symbols::factory::new(Off);
    let parent_schema = Shape::from(vec![
        ShapeColumn {
            name: name("parent"),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: name("ptag"),
            kind: CellKind::Number,
        },
    ]);
    let child_schema = Shape::from(vec![
        ShapeColumn {
            name: name("parent"),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: name("child"),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: name("kind"),
            kind: CellKind::Symbol,
        },
    ]);
    let (drop_witness_join, rejoin_children) = blind_select_operators();
    let base_children = ops::OperatorCall::Base(0_u32.into());
    let emit_project = ops::OperatorCall::Project(ops::ProjectArguments {
        from: 0_usize.into(),
        columns: vec![name("parent"), name("kind"), name("child")],
    });
    let in_children = [ops::PlanInput::Relation(1_u32.into())];
    let in_step1 = [
        ops::PlanInput::Relation(0_u32.into()),
        ops::PlanInput::Node(0_u32.into()),
    ];
    let in_step2 = [
        ops::PlanInput::Node(1_u32.into()),
        ops::PlanInput::Node(0_u32.into()),
    ];
    let in_step3 = [ops::PlanInput::Node(2_u32.into())];
    let run_size = |count: usize| -> ScaleMetrics {
        let mut dict =
            fixture_words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
        let kind_word = u64::from(u32::from(
            fixture_words.intern(&mut dict, b"stmt".as_slice().into()),
        ));
        let parent_tbl = TestTable::from_rows(&parent_schema, &[&[1_u64, 99_u64]]);
        let child_rows: Vec<[u64; 3]> = (0..count)
            .map(|idx| [1_u64, 1_000_u64 + u64::try_from(idx).unwrap(), kind_word])
            .collect();
        let child_tbl = TestTable::from_rows(
            &child_schema,
            &child_rows
                .iter()
                .map(<[u64; 3]>::as_slice)
                .collect::<Vec<_>>(),
        );
        let mut work = build_declared_work(
            &[
                (&base_children, &in_children),
                (&drop_witness_join, &in_step1),
                (&rejoin_children, &in_step2),
                (&emit_project, &in_step3),
            ],
            &[parent_schema.clone(), child_schema.clone()],
            vec![parent_tbl, child_tbl],
            dict,
        );
        measure_declared_run(&mut work, count)
    };
    let small = run_size(100);
    let quad = run_size(400);
    assert_linear_scaling("blind_key_dropping_select", 100, 400, &small, &quad, 6);
}

/// Build a two-source `grp = grp` equijoin `Select` projecting `(grp, val)`.
fn make_grp_pair_join(lhs_alias: &str, rhs_alias: &str, val_alias: &str) -> ops::OperatorCall {
    let lhs_a = ops::SourceAlias::Written(lhs_alias.to_owned().into());
    let rhs_a = ops::SourceAlias::Written(rhs_alias.to_owned().into());
    let val_a = ops::SourceAlias::Written(val_alias.to_owned().into());
    let cond = ops::PlanExpression::Compare(ops::RowComparison {
        comparator: ops::Comparator::Equal,
        left: Box::new(expr_col(lhs_a.clone(), "grp")),
        right: Box::new(expr_col(rhs_a.clone(), "grp")),
    });
    ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![
            ops::SelectSource {
                step: 0_usize.into(),
                alias: lhs_a.clone(),
            },
            ops::SelectSource {
                step: 1_usize.into(),
                alias: rhs_a,
            },
        ],
        columns: ops::SelectedColumns::Items(
            vec![
                ops::SelectItem {
                    name: name("grp"),
                    value: expr_col(lhs_a, "grp"),
                },
                ops::SelectItem {
                    name: name("val"),
                    value: expr_col(val_a, "val"),
                },
            ]
            .into(),
        ),
        condition: ops::RowCondition::Tested(cond.into()),
        probe: ops::ProbeMark::Unmarked,
        count: ops::CountMark::Unmarked,
    })
}

/// Build the 17-node `HeavyPartition` pushdown workload (`calls`, `inputs`) for a selective driver.
fn build_pushdown_steps() -> (Vec<ops::OperatorCall>, Vec<Vec<ops::PlanInput<'static>>>) {
    let filter_col = |col: &str, op: ops::Comparator, rhs: i64| -> ops::OperatorCall {
        ops::OperatorCall::Select(ops::SelectArguments {
            sources: vec![ops::SelectSource {
                step: 0_usize.into(),
                alias: ops::SourceAlias::Unwritten,
            }],
            columns: ops::SelectedColumns::All,
            condition: ops::RowCondition::Tested(
                ops::PlanExpression::Compare(ops::RowComparison {
                    comparator: op,
                    left: Box::new(expr_col(ops::SourceAlias::Unwritten, col)),
                    right: Box::new(ops::PlanExpression::Number(ops::PlanNumber::Whole(
                        rhs.into(),
                    ))),
                })
                .into(),
            ),
            probe: ops::ProbeMark::Unmarked,
            count: ops::CountMark::Unmarked,
        })
    };
    let data_cat = ops::PlanInput::Catalog {
        input: 0_u32.into(),
        relation: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 0_usize.into(),
    };
    let driver_cat = ops::PlanInput::Catalog {
        input: 1_u32.into(),
        relation: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 1_usize.into(),
    };
    let mut calls = Vec::with_capacity(17);
    let mut inputs: Vec<Vec<ops::PlanInput<'static>>> = Vec::with_capacity(17);
    calls.push(filter_col("val", ops::Comparator::GreaterOrEqual, 0));
    inputs.push(vec![data_cat]);
    calls.push(filter_col("val", ops::Comparator::Equal, 999_999));
    inputs.push(vec![ops::PlanInput::Node(0_u32.into())]);
    let s_anti = ops::OperatorCall::Antijoin(ops::AntijoinArguments {
        left: 0_usize.into(),
        right: 1_usize.into(),
        left_on: vec![name("grp"), name("val")],
        right_on: vec![name("grp"), name("val")],
    });
    for step_idx in 2_u32..13_u32 {
        let prev = if step_idx == 2 { 0_u32 } else { step_idx - 1 };
        calls.push(s_anti.clone());
        inputs.push(vec![
            ops::PlanInput::Node(prev.into()),
            ops::PlanInput::Node(1_u32.into()),
        ]);
    }
    calls.push(make_grp_pair_join("a", "b", "a"));
    inputs.push(vec![
        ops::PlanInput::Node(12_u32.into()),
        ops::PlanInput::Node(12_u32.into()),
    ]);
    calls.push(ops::OperatorCall::GroupMax(ops::GroupOrderArguments {
        from: 0_usize.into(),
        keys: vec![name("grp")],
        order: name("val"),
    }));
    inputs.push(vec![ops::PlanInput::Node(13_u32.into())]);
    calls.push(filter_col("grp", ops::Comparator::GreaterOrEqual, 0));
    inputs.push(vec![driver_cat]);
    calls.push(make_grp_pair_join("d", "h", "h"));
    inputs.push(vec![
        ops::PlanInput::Node(15_u32.into()),
        ops::PlanInput::Node(14_u32.into()),
    ]);
    (calls, inputs)
}

/// Selective-vs-heavy partition-keyed pushdown (0-row and 2-row driver joined to a 15-node
/// `FaultRisk::Clean` derived `Select`/`Antijoin`/self-join subgraph over `N` vs `4N` rows):
/// guarantees pushdown prevents evaluating the toxic `N`-row non-matching partition self-join.
#[test]
fn selective_driver_partition_keyed_pushdown_scales_linearly_n_vs_4n() {
    if !crate::isolated(concat!(
        module_path!(),
        "::selective_driver_partition_keyed_pushdown_scales_linearly_n_vs_4n"
    )) {
        return;
    }
    let data_schema = Shape::from(vec![
        ShapeColumn {
            name: name("grp"),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: name("val"),
            kind: CellKind::Number,
        },
    ]);
    let driver_schema = Shape::from(vec![ShapeColumn {
        name: name("grp"),
        kind: CellKind::Node,
    }]);
    let (calls, inputs) = build_pushdown_steps();
    let step_refs: Vec<(&ops::OperatorCall, &[ops::PlanInput<'static>])> = calls
        .iter()
        .zip(&inputs)
        .map(|(call, ins)| (call, ins.as_slice()))
        .collect();
    let run_case =
        |toxic_rows: usize, driver_rows: &[&[u64]], expected_out: usize| -> ScaleMetrics {
            let mut rows: Vec<[u64; 2]> = Vec::with_capacity(toxic_rows + 2);
            rows.push([1_u64, 5_u64]);
            rows.push([2_u64, 5_u64]);
            for idx in 0..toxic_rows {
                rows.push([999_u64, u64::try_from(idx + 1).unwrap()]);
            }
            let data_tbl = TestTable::from_rows(
                &data_schema,
                &rows.iter().map(<[u64; 2]>::as_slice).collect::<Vec<_>>(),
            );
            let driver_tbl = TestTable::from_rows(&driver_schema, driver_rows);
            let dict = ryo_symbols::factory::new(Off)
                .layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
            let mut work = build_declared_work(
                &step_refs,
                &[data_schema.clone(), driver_schema.clone()],
                vec![data_tbl, driver_tbl],
                dict,
            );
            measure_declared_run(&mut work, expected_out)
        };

    let two_rows: &[&[u64]] = &[&[1_u64], &[2_u64]];
    let small_two = run_case(150, two_rows, 2);
    let quad_two = run_case(600, two_rows, 2);
    assert_linear_scaling(
        "partition_keyed_pushdown_2row_driver",
        150,
        600,
        &small_two,
        &quad_two,
        6,
    );

    let empty_rows: &[&[u64]] = &[];
    let small_zero = run_case(150, empty_rows, 0);
    let quad_zero = run_case(600, empty_rows, 0);
    assert!(
        small_zero.max_bytes > 0 && small_zero.total_blocks > 0,
        "0-row driver must execute the measurable driver probe window"
    );
    assert_eq!(
        quad_zero.max_bytes, small_zero.max_bytes,
        "0-row driver max_bytes must be independent of N vs 4N: {} vs {}",
        small_zero.max_bytes, quad_zero.max_bytes
    );
    assert_eq!(
        quad_zero.total_blocks, small_zero.total_blocks,
        "0-row driver total_blocks must be independent of N vs 4N: {} vs {}",
        small_zero.total_blocks, quad_zero.total_blocks
    );
}
