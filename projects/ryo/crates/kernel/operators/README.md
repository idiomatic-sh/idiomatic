# idiomatic-sh-ryo-operators

Ryo uses this catalog of relational operators to resolve query names, check output schemas and prepare calls for workers. Workers preserve the order of fallible conjuncts. A dynamic `Matches` call with an invalid pattern now reports `InvalidPattern` even if a later check for an absent syntax kind, an empty fact set, or an index key would have silently pruned the row. An earlier rejecting check still short-circuits the call.

## Usage example

```rust
use ryo_operators::operator_catalog::concepts::operator_bindings;
use ryo_operators::compare::concepts::scalar_vm::interface::{RegisterMachineServicePort as _, ScalarVmServicePort};
use ryo_operators::compare::types::{AnswerBank, Scalar, SourceColumns};
use ryo_operators::kernels::concepts::flat_eval::interface::{FlatCompilerServicePort as _, FlatEvalServicePort};
use ryo_operators::kernels::concepts::flat_eval::schema::Register;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::RowNumber;
use operator_bindings::interface::OperatorBindingsServicePort as _;
use operator_bindings::types::SelectedRecipe;
use ryo_operators::operands::types::{ConstantRow, StepInputs};
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_operators::operator_catalog::types::{OperatorCall, OperatorLookup, OperatorName, RowsArguments, UnionArguments};
use ryo_operators::steps::types::StepNumber;
use ryo_operators::{compare::interface::CompareServicePort, compare::types::Function, compare::types::PredicateOutcome, scalar_selection::interface::ScalarSelectionServicePort};
use ryo_operators::compare::concepts::{evaluation_binding, glob_matching, glob_pattern, scalar_vm};
use ryo_operators::{worker::interface::WorkerServicePort as _, prefix::interface::PrefixServicePort as _};
use ryo_operators::prepare::concepts::{step_snapshot, prefix_pattern_snapshot, prefix_snapshot};
use ryo_operators::snapshot;
use ryo_operators::run::concepts::{prefix_match, prefix_pattern_walk, prefix_pattern_eval, prefix_eval, prefix_materialize, prefix_union};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_tree::tree_read::types::Presence;
use ryo_operators::operator_catalog::collections::operators::project::types::ProjectWriter;

let bindings = operator_bindings::factory::new(instrumentation::Off);
let literals = RowsArguments {
    columns: vec!["path".to_owned().into()],
    rows: vec![ConstantRow { cells: vec!["lib.rs".to_owned().into()] }],
};
let call = OperatorCall::Rows(literals.clone().into());
let SelectedRecipe::Rows(rows) = bindings.bind_item(&call, &[]).unwrap() else {
    panic!("expected literals awaiting interning")
};
assert_eq!(rows.as_ref(), &literals);
let catalog = ryo_operators::operator_catalog::factory::new(bindings, instrumentation::Off);
assert!(matches!(
    catalog.find("join".into()),
    OperatorLookup::Named(OperatorName::Join)
));
let first = StepNumber::from(3);
let second = StepNumber::from(1);
let call = OperatorCall::Union(UnionArguments {
    left: first,
    right: second,
    extra: Vec::new(),
});
assert_eq!(catalog.name(&call), OperatorName::Union);
assert_eq!(catalog.inputs(&call), StepInputs(vec![first, second]));

#[derive(Clone)]
struct UseSuffix;
impl ScalarSelectionServicePort for UseSuffix {
    fn select(&self, function: Function) -> Function {
        match function {
            Function::StartsWith => Function::EndsWith,
            other => other,
        }
    }
}

let patterns = glob_pattern::factory::new(instrumentation::Off);
let compiler = glob_matching::factory::new(instrumentation::Off, patterns);
let scalar = scalar_vm::factory::new(instrumentation::Off, UseSuffix);
let evaluation = evaluation_binding::factory::new(scalar, compiler, instrumentation::Off);
let compare = ryo_operators::compare::factory::new(evaluation, instrumentation::Off);
let test = compare.bind(Function::StartsWith, b".rs".as_slice().into()).unwrap();
assert_eq!(
    compare.holds(&test, b"lib.rs".as_slice().into()),
    PredicateOutcome::Holds
);

// Bind one set of scan columns for both compilation and execution.
fn check_rows<C: ColumnReadServicePort, F: FlatEvalServicePort>(
    flat: &F,
    vm: &mut impl ScalarVmServicePort,
    answers: &mut AnswerBank,
    columns: &[SourceColumns<C>],
    predicate: &Scalar,
    rows: &[RowNumber],
) -> Result<PredicateOutcome, OperatorFault> {
    let compiler = F::Compiler::from((flat, columns));
    let code = compiler.compile_value(predicate);
    // A custom machine can inspect each instruction through the program's slice.
    assert!(matches!(code.last().map(|step| step.dst), Some(Register(0))));
    let mut machine = vm.row_machine(answers)(columns);
    machine.execute_program(&code, rows).map(PredicateOutcome::from)
}

let kit = instrumentation::Off;
let indexes = ryo_table::row_lookup::factory::new(kit, IndexSpare::default());
let lookup = ryo_tree::tree_lookup::factory::new(
    kit,
    indexes,
    ryo_tree::numbering::factory::new(kit),
    ryo_tree::tree_text::factory::new(kit),
);
let codec = move |kit: instrumentation::Off| {
    let steps = step_snapshot::factory::new(kit);
    let patterns = prefix_pattern_snapshot::factory::new(kit);
    let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, kit);
    snapshot::factory::new(steps, prefixes, kit)
};

let prefix = move |kit: instrumentation::Off| {
    let pass = prefix_match::factory::new(kit, lookup);
    let walk = prefix_pattern_walk::factory::new(kit, pass.clone());
    let patterns = prefix_pattern_eval::factory::new(kit, pass.clone(), walk);
    let groups = ryo_operators::run::concepts::row_groups::factory::new(kit, ProjectWriter::default());
    let tables = prefix_materialize::factory::new(kit, pass.clone(), patterns.clone(), groups, ryo_operators::run::concepts::writers::factory::new(kit));
    let unions = prefix_union::factory::new(kit, patterns.clone(), tables.clone(), ryo_operators::run::concepts::writers::factory::new(kit));
    let scan = prefix_eval::factory::new(kit, pass, patterns.clone(), unions.clone());
    ryo_operators::prefix::factory::new(kit, scan, patterns, tables, unions)
};
let worker = ryo_operators::factory::new(kit, codec, prefix);
let empty = ryo_operators::prepare::types::PreparedProgram::default();
assert_eq!(worker.prefix().has_matchers(&empty), Presence::Absent);
```
