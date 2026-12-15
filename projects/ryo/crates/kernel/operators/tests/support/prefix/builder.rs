//! Compile one kind filter and rescan the same file with reusable buffers.
use crate::{
    builder,
    tables::{Store, TestTable},
};
use instrumentation::Off;
use ryo_operators::{
    self as ops, Prepare as _, prefix::interface::PrefixServicePort as _, prepare::service as plan,
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, Count, ShapeColumn},
};
use ryo_tree::{
    tree_events::interface::TreeEventsServicePort as _,
    tree_read::{interface::TreeReadServicePort as _, types::Presence},
};

fn select() -> ops::OperatorCall {
    let condition = ops::PlanExpression::Compare(ops::RowComparison {
        comparator: ops::Comparator::Equal,
        left: Box::new(ops::PlanExpression::Column(ops::ExpressionColumn {
            alias: ops::SourceAlias::Unwritten,
            column: "kind".to_owned().into(),
        })),
        right: Box::new(ops::PlanExpression::Literal(ops::PlanConstant::Text(
            "ident".to_owned().into(),
        ))),
    });
    ops::OperatorCall::Select(ops::SelectArguments {
        sources: vec![ops::SelectSource {
            step: 0.into(),
            alias: ops::SourceAlias::Unwritten,
        }],
        columns: ops::SelectedColumns::All,
        condition: ops::RowCondition::Tested(condition.into()),
        count: ops::CountMark::Unmarked,
        probe: ops::ProbeMark::Unmarked,
    })
}

fn program<Words>(
    context: &mut builder::Context<Words>,
    kinds: &TestTable,
) -> (ops::PreparedProgram, ops::PlanNodeId)
where
    Words: ryo_symbols::intern::interface::InternServicePort,
{
    let columns = [0.into(), 1.into(), 2.into(), 3.into(), 4.into()];
    let source = ops::PlanInput::Tree(ops::TreeInput {
        relation: 0.into(),
        catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 0.into(),
        form: ops::TreeForm::Elements,
        columns: &columns,
    });
    let shape = Shape::from(
        [
            ("id", CellKind::Node),
            ("kind", CellKind::Symbol),
            ("text", CellKind::Symbol),
            ("file", CellKind::File),
            ("span", CellKind::Span),
        ]
        .map(|(name, kind)| ShapeColumn {
            name: name.to_owned().into(),
            kind,
        })
        .to_vec(),
    );
    let mut logical = plan::logical_program();
    plan::input(&mut logical, source, shape);
    let base = ops::OperatorCall::Base(0.into());
    let first = [source];
    let root = plan::node(
        &mut logical,
        ops::LogicalNode {
            call: &base,
            inputs: ops::PlanInputList(&first),
            scope: ops::StepScope::PerFile,
        },
    );
    let filter = select();
    let second = [ops::PlanInput::Node(root)];
    let node = plan::node(
        &mut logical,
        ops::LogicalNode {
            call: &filter,
            inputs: ops::PlanInputList(&second),
            scope: ops::StepScope::PerFile,
        },
    );
    plan::emit(&mut logical, 0.into(), node, 0.into());
    let words = context.dictionaries.clone();
    let plan = ops::PrepareService::new(builder::kernels(words.clone(), Off), words, Off)
        .prepare(&logical, kinds.vocabulary_words(), &mut context.dictionary)
        .expect("valid element query");
    (plan, node)
}
/// Prepare the two-node kind selection and its matching vocabulary.
pub(crate) fn kind_filter() -> (
    builder::Context<impl ryo_symbols::intern::interface::InternServicePort>,
    TestTable,
    ops::PreparedProgram,
    ops::PlanNodeId,
) {
    let words = ryo_symbols::factory::new(Off);
    let mut dictionary = words.layer(&ryo_symbols::lookup::types::FrozenDictionary::default());
    let kinds = TestTable::vocabulary(["root", "ident", "number"].map(|name| {
        u64::from(u32::from(
            words.intern(&mut dictionary, name.as_bytes().into()),
        ))
        .into()
    }));
    let mut context = builder::Context {
        dictionaries: words,
        rendered: std::collections::BTreeMap::new(),
        dictionary,
        bytes: b"x".to_vec(),
    };
    let (plan, node) = program(&mut context, &kinds);
    (context, kinds, plan, node)
}

/// Scan a file whose only token is either an identifier or a number.
pub(crate) fn scan(kind: u16) -> impl FnMut() -> (Count, Presence) {
    let (mut context, kinds, plan, node) = kind_filter();
    let mut tree = builder::empty_tree();
    let writer = tree.writer(2.into());
    writer.enter_node(0.into(), 0.into(), 0.into());
    writer.token(kind.into(), 0.into(), 0.into(), 1.into());
    writer.leave_node(1.into());
    let _root = writer.finished();
    let prefix = builder::prefix(Off, &tree);
    let mut worker = ops::FileBuffers::from(Store::<false>::default());
    let inputs = builder::Inputs::<_, false> {
        tables: Vec::new(),
        hosted: Vec::new(),
        closed: false,
        file: 7.into(),
        fail_next_fill: false,
        tree,
        grammar_kinds: kinds,
        grammar_fields: TestTable::vocabulary([]),
        text_policy: vec![ops::TextCarriage::Omitted; 3],
        extent: ops::NativeExtent::Own,
    };
    move || {
        ops::run::service::clear_file_memo(&mut worker);
        prefix.run_prefix_pass(
            &plan,
            &[node],
            &ops::PrefixPassInput {
                tree: inputs.tree.as_ref(),
                source: context.bytes.as_slice().into(),
                kind_words: inputs.grammar_kinds.vocabulary_words(),
                field_words: &[],
                text_kinds: &inputs.text_policy,
            },
            |_| ops::NativeExtent::Own,
            &mut worker,
        );
        (
            prefix.compiled_matcher_count(&plan),
            prefix.is_known_empty(&plan, node, &mut worker, &inputs, &mut context),
        )
    }
}
