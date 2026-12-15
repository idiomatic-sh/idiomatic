//! Native tree rows decoded against the current file resources.
#![cfg(test)]
use crate::run::service::ended;
use crate::test_tables::TestTable;
use crate::test_worker as builder;
use crate::{NodeTable, OperatorCall, PlanInput};
use instrumentation::Off;
use ryo_table::{CellKind, Shape, ShapeColumn};
use ryo_tree::{FileTreeFactory, FileTrees as _};

#[test]
fn kind_and_field_words_come_from_plan_inputs() {
    use crate::{NativeExtent, Resources as _, TextCarriage, TreeForm, TreeInput};

    use ryo_table::CellWord;
    use ryo_tree::TreeWrite as _;
    let raw = "a\r\nβ\rc".as_bytes();
    let spell = |work: &mut builder::Work<Off, _>, word: &[u8]| {
        u64::from(u32::from(work.context.intern_word(word.into())))
    };
    for (form, width) in [
        (TreeForm::Elements, 5_u32),
        (TreeForm::Edges, 5_u32),
        (TreeForm::Places, 9_u32),
        (TreeForm::TokenLinks, 5_u32),
    ] {
        let shape = Shape::from(
            (0..width)
                .map(|n| ShapeColumn {
                    name: format!("column{n}").into(),
                    kind: CellKind::Number,
                })
                .collect::<Vec<_>>(),
        );
        let supplied = (0..width).map(|n| 81 + u64::from(n)).collect::<Vec<_>>();
        let table = TestTable::from_rows(&shape, &[&supplied]);
        let source = TreeInput {
            relation: 0.into(),
            catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
            slot: 0.into(),
            form,
            columns: &[],
        };
        let mut work = builder::restore_graph(
            ryo_symbols::factory::new(Off),
            &[(&OperatorCall::Base(0.into()), &[PlanInput::Tree(source)])],
            &[shape],
            vec![table],
            Off,
        )
        .unwrap();
        work.context.bytes = raw.to_vec();
        let empty = spell(&mut work, b"");
        let decoded = spell(&mut work, b"decoded");
        work.input.grammar_kinds =
            TestTable::vocabulary([CellWord::from(851), CellWord::from(936)]);
        work.input.grammar_fields = TestTable::vocabulary([CellWord::from(80), CellWord::from(88)]);
        work.input.text_policy = vec![TextCarriage::Omitted, TextCarriage::Carries];
        let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 2.into());
        writer.enter_node(0.into(), 0.into(), 0.into());
        writer.decoded_token(1.into(), 1.into(), 3.into(), 5.into(), "decoded".into());
        writer.leave_node(7.into());
        let _root = ryo_tree::tree_write::service::finished(&mut writer);
        work.input.extent = NativeExtent::Whole;
        let NodeTable::Materialized(native) = builder::execute(&mut work).unwrap() else {
            panic!("missing native rows");
        };
        let span = (3_u64 << 32_i32) | 5;
        let expected = match form {
            TreeForm::Elements => vec![vec![0, 851, empty, 0, 7], vec![1, 936, decoded, 0, span]],
            TreeForm::Edges => vec![vec![0, 1, 0, 88, 0]],
            TreeForm::Places => vec![
                vec![0, 0, 7, 1, 3, 0, 7, 0, 1],
                vec![1, 0, span, 2, 2, 3, 5, 0, 2],
            ],
            TreeForm::TokenLinks => vec![supplied.clone()],
        };
        assert_eq!(native.rows_as_words(), expected, "{form:?}");
        assert_eq!(
            work.worker.as_ref().lines.is_empty(),
            form != TreeForm::Places
        );
        ended(&mut work.worker);
        work.input.grammar_fields = TestTable::vocabulary([80.into(), 93.into()]);
        work.input.text_policy[1] = TextCarriage::Omitted;
        let NodeTable::Materialized(next) = builder::execute(&mut work).unwrap() else {
            panic!("missing second file");
        };
        match form {
            TreeForm::Edges => assert_eq!(next.rows_as_words(), [vec![0, 1, 0, 93, 0]]),
            TreeForm::Elements => assert_eq!(next.rows_as_words()[1][2], empty),
            TreeForm::Places | TreeForm::TokenLinks => assert_eq!(next.rows_as_words(), expected),
        }
        ended(&mut work.worker);
        work.input.extent = NativeExtent::Filled;
        let NodeTable::Materialized(filled) = builder::execute(&mut work).unwrap() else {
            panic!("missing provider override");
        };
        assert_eq!(filled.rows_as_words(), [supplied]);
    }
}

/// A caller can request only host locations even when a syntax embedding is attached.
#[test]
fn places_respect_the_requested_file_extent() -> Result<(), crate::OperatorFault> {
    use crate::{NativeExtent, TreeForm, TreeInput};
    use ryo_tree::{EmbeddedMapping, EmbeddedText, TreeRead as _, TreeWrite as _};
    let locations = columns(&[("id", CellKind::Node), ("span", CellKind::Span)]);
    let physical = [0.into(), 2.into()];
    let input = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: ryo_relations::catalog::types::Relation::SourceLocation,
        slot: 0.into(),
        form: TreeForm::Places,
        columns: &physical,
    });
    let mut work = builder::restore_graph(
        ryo_symbols::factory::new(Off),
        &[(&OperatorCall::Base(0.into()), &[input])],
        &[locations],
        vec![],
        Off,
    )?;
    let mut writer = ryo_tree::tree_write::service::writer(&mut work.input.tree, 2.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(0.into(), 0.into(), 1.into(), 3.into());
    writer.leave_node(3.into());
    let _attached = writer.embed(
        1.into(),
        EmbeddedText {
            text: "x".into(),
            mapping: EmbeddedMapping::WholeHost,
        },
    );
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.leave_node(1.into());
    let tree = ryo_tree::tree_write::service::finished(&mut writer);
    assert_eq!(u32::from(tree.own_end()), 2);
    assert_eq!(usize::from(tree.element_count()), 3);
    let host_span = (1_u64 << 32_i32) | 3;
    for (extent, expected) in [
        (NativeExtent::Own, vec![vec![0, 3], vec![1, host_span]]),
        (
            NativeExtent::Whole,
            vec![vec![0, 3], vec![1, host_span], vec![2, host_span]],
        ),
    ] {
        work.input.extent = extent;
        let NodeTable::Materialized(table) = builder::execute(&mut work)? else {
            panic!("location projection must publish rows");
        };
        assert_eq!(table.rows_as_words(), expected);
        ended(&mut work.worker);
    }
    Ok(())
}

const TREE_ROWS: &str =
    "crates/ryo/crates/operators/src/inbound/use_cases/run/use_case_test/tree_rows/test.rs";
/// Each file view has an ordinary table with the same schema for the direct/whole comparison.
fn columns(fields: &[(&str, CellKind)]) -> Shape {
    fields
        .iter()
        .map(|&(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .collect::<Vec<_>>()
        .into()
}

#[test]
fn file_tree_order_and_roots() -> Result<(), crate::OperatorFault> {
    use crate::{NativeExtent, Resources as _, TreeForm, TreeInput, test_probes, test_streams};

    let (tree, ids) = test_probes::hierarchy();
    let element = columns(&[("id", CellKind::Node), ("kind", CellKind::Symbol)]);
    let edge = columns(&[("parent", CellKind::Node), ("child", CellKind::Node)]);
    let projection = [0.into(), 1.into()];
    let input = |relation: u32, form| {
        PlanInput::Tree(TreeInput {
            relation: relation.into(),
            catalog: if form == TreeForm::Elements {
                ryo_relations::catalog::types::Relation::SyntaxTree
            } else {
                ryo_relations::catalog::types::Relation::SyntaxChild
            },
            slot: 0.into(),
            form,
            columns: &projection,
        })
    };
    let words = test_streams::equals("kind", "word");
    let edges = test_streams::project(&["child"]);
    let mut work = builder::restore_graph(
        ryo_symbols::factory::new(Off),
        &[
            (&words, &[input(0_u32, TreeForm::Elements)]),
            (&edges, &[input(1_u32, TreeForm::Edges)]),
        ],
        &[element, edge],
        vec![],
        Off,
    )?;
    work.input.tree = tree;
    work.input.extent = NativeExtent::Whole;
    work.input.grammar_kinds =
        TestTable::vocabulary(["unused", "file", "word", "group"].map(|text| {
            u64::from(u32::from(work.context.intern_word(text.as_bytes().into()))).into()
        }));
    let all = test_streams::output(&mut work, 0)?;
    let word_ids = [u64::from(ids[1]), u64::from(ids[3])];
    crate::cases::check(
        TREE_ROWS,
        "a_tree_select_reads_its_roots_in_tree_order",
        &word_ids.to_vec(),
        &all.iter().map(|row| row[0]).collect(),
    );
    let mut children = ids[1..].iter().map(|&id| u64::from(id)).collect::<Vec<_>>();
    children.sort_unstable();
    crate::cases::check(
        TREE_ROWS,
        "the_edges_of_the_tree_skip_its_root",
        &children,
        &test_streams::output(&mut work, 1)?
            .iter()
            .map(|row| row[0])
            .collect(),
    );
    ended(&mut work.worker);
    work.input.tree = FileTreeFactory::new(Off).empty();
    assert_eq!(test_streams::output(&mut work, 0)?, Vec::<Vec<u64>>::new());
    Ok(())
}
fn nested() -> (ryo_tree::FileTree<Off>, Vec<u64>) {
    use ryo_tree::{TreeRead as _, TreeWrite as _};
    let mut tree = FileTreeFactory::new(Off).empty();
    let mut sink = ryo_tree::tree_write::service::writer(&mut tree, 6.into());
    sink.enter_node(0.into(), 0.into(), 0.into());
    sink.enter_node(1.into(), 0.into(), 0.into());
    for pos in 0..3_u32 {
        sink.token(2.into(), 0.into(), pos.into(), (pos + 1).into());
    }
    sink.leave_node(3.into());
    sink.token(2.into(), 0.into(), 3.into(), 4.into());
    sink.leave_node(4.into());
    let read = ryo_tree::tree_write::service::finished(&mut sink);
    let children = read
        .child_rows(1.into())
        .map(|id| u64::from(u32::from(id)))
        .collect::<Vec<_>>();
    assert_eq!(children.len(), 3);
    (tree, children)
}
#[test]
fn children_of_the_native_relation() -> Result<(), crate::OperatorFault> {
    use crate::{NativeExtent, TreeForm, TreeInput, test_streams};
    use ryo_tree::TreeWrite as _;
    let (tree, children) = nested();
    let leaf = children[0];
    let edge = columns(&[("parent", CellKind::Node), ("child", CellKind::Node)]);
    let driver = columns(&[("wanted", CellKind::Node)]);
    let physical = [0.into(), 1.into()];
    let source = PlanInput::Tree(TreeInput {
        relation: 1.into(),
        catalog: ryo_relations::catalog::types::Relation::SyntaxChild,
        slot: 0.into(),
        form: TreeForm::Edges,
        columns: &physical,
    });
    let call = test_streams::join(
        "wanted",
        "parent",
        &[("origin", "l", "wanted"), ("child", "r", "child")],
    );
    let anti = OperatorCall::Antijoin(crate::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["wanted".to_owned().into()],
        right_on: vec!["parent".to_owned().into()],
    });
    let shapes = [driver.clone(), edge.clone()];
    let inputs = [PlanInput::Supplied(0.into()), source];
    let recorder = instrumentation::recording::Recorder::default();
    let sentinel = TestTable::from_rows(&edge, &[&[1, 99]]);
    let mut work = builder::restore_graph(
        ryo_symbols::factory::new(Off),
        &[(&call, &inputs), (&anti, &inputs)],
        &shapes,
        vec![
            TestTable::from_rows(&driver, &[&[1], &[leaf]]),
            sentinel.clone(),
        ],
        recorder.clone(),
    )?;
    work.input.tree = tree;
    work.input.extent = NativeExtent::Whole;
    let actual = test_streams::output(&mut work, 0)?;
    let expected = children
        .into_iter()
        .map(|id| vec![1, id])
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
    let threads = recorder.snapshot().unwrap().threads;
    let observed =
        threads[&std::thread::current().id()].points["operators.kernel.select"].counts["rows_in"];
    crate::cases::check(
        TREE_ROWS,
        "a_probe_of_the_tree_is_fed_the_rows_it_finds",
        &5,
        &observed,
    );
    let posted = sentinel
        .reader()
        .postings()
        .iter()
        .filter(|slot| slot.get().is_some())
        .count();
    crate::cases::check(
        TREE_ROWS,
        "a_probe_of_the_tree_builds_no_index",
        &0,
        &posted,
    );
    ended(&mut work.worker);
    work.input.tree = FileTreeFactory::new(Off).empty();
    let mut root = ryo_tree::tree_write::service::writer(&mut work.input.tree, 1.into());
    root.enter_node(0.into(), 0.into(), 0.into());
    root.leave_node(0.into());
    let _tree = ryo_tree::tree_write::service::finished(&mut root);
    work.input.tables[0] = TestTable::from_rows(&driver, &[&[0], &[0]]);
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/physical_plan/collections/rewrites/tree_probe/item_test.rs",
        "two_tree_probes_share_nothing",
        &Vec::<Vec<u64>>::new(),
        &test_streams::output(&mut work, 0)?,
    );
    crate::cases::check(
        TREE_ROWS,
        "an_antijoin_of_no_edges_keeps_its_rows_unread",
        &vec![vec![0], vec![0]],
        &test_streams::output(&mut work, 1)?,
    );
    Ok(())
}
