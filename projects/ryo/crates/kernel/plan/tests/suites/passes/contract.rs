//! Verify probe side selection through the public marking graph.

use crate::fixtures;
use crate::graph as setup;
use instrumentation::Off;
use ryo_plan::passes::interface::PassesServicePort as _;

#[test]
fn only_the_unused_right_join_input_becomes_a_probe() {
    let query = "let a = select id, file, span, kind from \"syntax-tree\";\n\
                 let b = select id, kind from \"syntax-tree\";\n\
                 let j = select a.id as id, a.file as file, a.span as span from a as a join b as b on a.id = b.id;\n\
                 let p = project(from=j, columns=[\"id\", \"file\", \"span\"]);\n\
                 emit p subject \"file\" key(\"span\");";
    let pack = fixtures::mixed_pack(
        query,
        "let n = select id, file, span from \"syntax-tree\"; emit n subject file key(span);",
    );
    let mut steps = fixtures::unmarked_steps(&pack);
    assert_eq!(fixtures::probe_sides(&steps), Vec::<usize>::new());
    setup::passes(Off).mark(&mut steps);
    assert_eq!(fixtures::probe_sides(&steps), [1]);
}
