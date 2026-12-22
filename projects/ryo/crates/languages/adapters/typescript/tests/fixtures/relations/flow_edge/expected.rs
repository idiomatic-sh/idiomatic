// The rows `relations/flow_edge/input.ts` must give.
// Control and exception transfers retain their original outgoing ordinals.

use super::super::reading::{Expected, FlowEdgeExpectedRow, expected_rows, file, name, number};

/// The rows, in the order the language gives them.
const ROWS: &[FlowEdgeExpectedRow] = &[
    FlowEdgeExpectedRow { source: number(1), target: number(0), edge_kind: name("exception"), ordinal: number(2), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(1), target: number(11), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(3), target: number(2), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(3), target: number(4), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(4), target: number(2), edge_kind: name("exception"), ordinal: number(2), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(4), target: number(5), edge_kind: name("control"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(4), target: number(6), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(5), target: number(2), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(5), target: number(4), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(6), target: number(2), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(6), target: number(7), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(7), target: number(2), edge_kind: name("exception"), ordinal: number(2), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(7), target: number(8), edge_kind: name("control"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(7), target: number(9), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(8), target: number(2), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(8), target: number(10), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(9), target: number(2), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(9), target: number(10), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(10), target: number(2), edge_kind: name("exception"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(11), target: number(0), edge_kind: name("exception"), ordinal: number(2), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(11), target: number(15), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(13), target: number(12), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(14), target: number(12), edge_kind: name("exception"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(15), target: number(0), edge_kind: name("exception"), ordinal: number(2), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(15), target: number(24), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(17), target: number(16), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(17), target: number(20), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(18), target: number(21), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(19), target: number(22), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(20), target: number(18), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(20), target: number(19), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(21), target: number(16), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(21), target: number(19), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(22), target: number(16), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(22), target: number(23), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(23), target: number(16), edge_kind: name("exception"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(24), target: number(0), edge_kind: name("exception"), ordinal: number(2), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(24), target: number(33), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(26), target: number(25), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(26), target: number(27), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(27), target: number(25), edge_kind: name("exception"), ordinal: number(2), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(27), target: number(29), edge_kind: name("control"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(27), target: number(31), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(28), target: number(25), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(28), target: number(27), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(29), target: number(25), edge_kind: name("exception"), ordinal: number(2), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(29), target: number(32), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(30), target: number(25), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(30), target: number(28), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(31), target: number(25), edge_kind: name("exception"), ordinal: number(1), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(31), target: number(32), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(32), target: number(25), edge_kind: name("exception"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(33), target: number(0), edge_kind: name("exception"), ordinal: number(2), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(33), target: number(36), edge_kind: name("control"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(35), target: number(34), edge_kind: name("exception"), ordinal: number(0), file: file("flow_edge/input.ts") },
    FlowEdgeExpectedRow { source: number(36), target: number(0), edge_kind: name("exception"), ordinal: number(0), file: file("flow_edge/input.ts") },
];

/// The rows the fixture's input must give, as the relations contract compares them.
pub(super) fn expected() -> Expected {
    expected_rows(ROWS)
}
