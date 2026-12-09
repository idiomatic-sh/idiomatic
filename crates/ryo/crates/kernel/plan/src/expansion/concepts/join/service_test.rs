//! Unit tests for lowering `join(...)` sugar calls into two-source `Select` steps.

use crate::cases::check_query;
use crate::expansion::concepts::join::service::lower_join_call;
use crate::expansion::concepts::state::types::{ObservationVisibility, PackExpander, ProgramScope};
use crate::expansion::service::calls;
use crate::expansion::types::{ExpansionAccess, Steps, StepsInner};
use crate::lower::types::{RuleContext, RuleEmit};
use instrumentation::Off;
use ryo_operators::{OperatorCall, OperatorCatalogService};
use ryo_relations::CatalogService;
use ryo_ryoql::{Attribution, Expression, QuerySpan};
use ryo_table::Shape;
use std::collections::{BTreeMap, HashMap};

#[test]
fn lower_join_call_lowers_two_relation_inputs_into_select() {
    let checked = check_query(
        "let j = join(left=\"syntax-tree\", right=\"comment\", left-on=[\"file\"], right-on=[\"file\"], output={id: [\"left\", \"id\"], file: [\"left\", \"file\"], span: [\"left\", \"span\"]});\n\
         emit j subject \"file\" key(\"span\");",
    );
    let Expression::Call(call) = &checked.linked.steps[0].expression else {
        panic!("expected join call");
    };
    let fragments = BTreeMap::new();
    let ops = OperatorCatalogService::new(Off);
    let access = ExpansionAccess {
        catalog: &CatalogService,
        operators: &ops,
    };
    let mut expander = PackExpander {
        steps: Steps::from(StepsInner {
            calls: Vec::new(),
            readers: Vec::new(),
            inputs: Vec::new(),
            shapes: Vec::new(),
            emitted: Vec::new(),
            emits: HashMap::new(),
            bases: Vec::new(),
            unwritten: RuleEmit::Unwritten,
            empty_shape: Shape::from(Vec::new()),
            file_inventory: None,
        }),
        numbers: hashbrown::HashTable::new(),
        hasher: hashbrown::DefaultHashBuilder::default(),
        relations: Vec::new(),
        relation_index: hashbrown::HashMap::new(),
        fragments: &fragments,
        instances: hashbrown::HashMap::new(),
        observed: hashbrown::HashMap::new(),
        observations_open: ObservationVisibility::Closed,
        context: &access,
        hosted: &[],
        declared: &[],
        bound_observations: &[],
    };
    let step = lower_join_call(
        &mut expander,
        &ProgramScope::default(),
        &RuleContext::default(),
        &call.arguments,
        &Attribution::Unlocated,
        QuerySpan {
            start: 0_usize.into(),
            end: 1_usize.into(),
        },
    )
    .expect("join call lowers");
    assert!(matches!(
        calls(&expander.steps).get(usize::from(step)),
        Some(OperatorCall::Select(select)) if select.sources.len() == 2
    ));
}
