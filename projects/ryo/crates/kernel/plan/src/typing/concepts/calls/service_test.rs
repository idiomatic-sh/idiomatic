//! Unit tests for call operator dispatch and set/antijoin/join typing.

use crate::cases::{check_query, typing_state};
use crate::typing::concepts::calls::service::CallTypes;
use crate::typing::concepts::select::service::SelectTypes;
use ryo_ryoql::Expression;

#[test]
fn type_call_validates_union_and_antijoin_calls() {
    let checked = check_query(
        "let a = select id, file, span from \"syntax-tree\";\n\
         let b = select id, file, span from \"syntax-tree\";\n\
         let u = union(left=a, right=b);\n\
         let d = antijoin(left=u, right=b, left-on=[\"id\"], right-on=[\"id\"]);\n\
         emit d subject \"file\" key(\"span\");",
    );
    let mut state = typing_state(&checked);
    let log = crate::cases::TestEventLog::default();
    let owner = CallTypes::new(log.clone());
    let point = "ryo_plan::typing::concepts::calls::service::type_call";
    assert_eq!(crate::cases::count_enters(&log.events(), point), 0);
    for step in &checked.linked.steps {
        let typed = match &step.expression {
            Expression::Select(select) => {
                SelectTypes::new(instrumentation::Off).type_select(&state, &step.name, select)
            }
            Expression::Call(call) => owner.type_call(&state, &step.name, call),
        }
        .expect("typed step");
        state.steps.push(typed);
    }
    assert_eq!(crate::cases::count_enters(&log.events(), point), 2);
    assert_eq!(crate::cases::count_leaves(&log.events(), point), 2);
    assert_eq!(state.steps.last().expect("final step").fields.len(), 3);
}
