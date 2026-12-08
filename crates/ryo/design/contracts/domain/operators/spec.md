# operators: Technical Requirements

## Operators crate directory structure

Target package layout derived from the [move inventory](moves.tsv), [test inventory](tests.tsv) and [build
brief](brief.md). The Django capture filenames below are proposed deliverables.

```text
idiomatic-sh-ryo-operators/
├── Cargo.toml
├── LICENSE
├── README.md
├── benches/
│   ├── archive/
│   │   └── sources/
│   │       ├── Cargo.toml.in
│   │       ├── django-operators.patch
│   │       ├── growth_reference.rs.in
│   │       ├── ordered-current.rs.in
│   │       ├── ordered-frozen.rs.in
│   │       └── ordered-study.rs.in
│   ├── performance.rs
│   ├── suites/
│   │   ├── compare.rs
│   │   ├── kernels.rs
│   │   ├── operator_catalog.rs
│   │   ├── prepare.rs
│   │   ├── run.rs
│   │   └── stops.rs
│   └── suites.rs
├── src/
│   ├── cases.rs
│   ├── compare/
│   │   ├── collections/
│   │   │   ├── functions/
│   │   │   │   ├── camel/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── camel.rs
│   │   │   │   ├── concat/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── concat.rs
│   │   │   │   ├── ends_with/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── ends_with.rs
│   │   │   │   ├── float_text_gte/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── float_text_gte.rs
│   │   │   │   ├── glob_any/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── glob_any.rs
│   │   │   │   ├── integer_successor/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── integer_successor.rs
│   │   │   │   ├── interface.rs
│   │   │   │   ├── kebab/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── kebab.rs
│   │   │   │   ├── lower/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── lower.rs
│   │   │   │   ├── matches/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── matches.rs
│   │   │   │   ├── natural_lt/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── natural_lt.rs
│   │   │   │   ├── numeric_gte/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── numeric_gte.rs
│   │   │   │   ├── pascal/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── pascal.rs
│   │   │   │   ├── snake/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── snake.rs
│   │   │   │   ├── starts_with/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   └── starts_with.rs
│   │   │   └── functions.rs
│   │   ├── collections.rs
│   │   ├── concepts/
│   │   │   ├── binding/
│   │   │   │   ├── interface.rs
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── binding.rs
│   │   │   ├── glob_matching/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── glob_matching.rs
│   │   │   ├── glob_pattern/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   └── types.rs
│   │   │   └── glob_pattern.rs
│   │   ├── concepts.rs
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── schema.rs
│   │   ├── schema_test.rs
│   │   ├── service.rs
│   │   ├── service_test/
│   │   │   ├── comparators/
│   │   │   │   ├── bindings/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── bindings.rs
│   │   │   │   ├── fixtures.rs
│   │   │   │   ├── prepared/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── prepared.rs
│   │   │   │   ├── test.rs
│   │   │   │   ├── worker/
│   │   │   │   │   └── test.rs
│   │   │   │   └── worker.rs
│   │   │   ├── comparators.rs
│   │   │   ├── matching/
│   │   │   │   └── test.rs
│   │   │   ├── matching.rs
│   │   │   ├── numbers/
│   │   │   │   └── test.rs
│   │   │   └── numbers.rs
│   │   ├── service_test.rs
│   │   ├── types/
│   │   │   └── conversions.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── compare.rs
│   ├── kernels/
│   │   ├── concepts/
│   │   │   ├── binding/
│   │   │   │   └── interface.rs
│   │   │   ├── binding.rs
│   │   │   ├── columns/
│   │   │   │   ├── schema.rs
│   │   │   │   └── schema_test.rs
│   │   │   ├── columns.rs
│   │   │   ├── ordered_sets/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── ordered_sets.rs
│   │   │   ├── partitions/
│   │   │   │   ├── schema.rs
│   │   │   │   └── schema_test.rs
│   │   │   ├── partitions.rs
│   │   │   ├── recipe/
│   │   │   │   ├── types.rs
│   │   │   │   └── types_test.rs
│   │   │   ├── recipe.rs
│   │   │   ├── select/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── select.rs
│   │   │   ├── storage/
│   │   │   │   ├── schema.rs
│   │   │   │   └── schema_test.rs
│   │   │   ├── storage.rs
│   │   │   ├── traversal/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── traversal.rs
│   │   │   ├── unary/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   └── unary.rs
│   │   ├── concepts.rs
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── schema.rs
│   │   ├── schema_test/
│   │   │   ├── adjacency/
│   │   │   │   └── test.rs
│   │   │   └── adjacency.rs
│   │   ├── schema_test.rs
│   │   ├── service.rs
│   │   ├── service_test/
│   │   │   ├── derived/
│   │   │   │   └── test.rs
│   │   │   └── derived.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── kernels.rs
│   ├── lib.rs
│   ├── operator_catalog/
│   │   ├── collections/
│   │   │   ├── operators/
│   │   │   │   ├── antijoin/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── antijoin.rs
│   │   │   │   ├── as_of/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── as_of.rs
│   │   │   │   ├── axis/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   ├── item_test/
│   │   │   │   │   │   ├── graph/
│   │   │   │   │   │   │   └── test.rs
│   │   │   │   │   │   └── graph.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── axis.rs
│   │   │   │   ├── base/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── base.rs
│   │   │   │   ├── capture/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   ├── item_test.rs
│   │   │   │   │   └── types.rs
│   │   │   │   ├── capture.rs
│   │   │   │   ├── closure/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── closure.rs
│   │   │   │   ├── cycles/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── cycles.rs
│   │   │   │   ├── difference/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── difference.rs
│   │   │   │   ├── extend/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── extend.rs
│   │   │   │   ├── fits_rendered/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── fits_rendered.rs
│   │   │   │   ├── follow/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── follow.rs
│   │   │   │   ├── group_count/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── group_count.rs
│   │   │   │   ├── group_digest/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── group_digest.rs
│   │   │   │   ├── group_max/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── group_max.rs
│   │   │   │   ├── group_min/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── group_min.rs
│   │   │   │   ├── group_ordinal/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── group_ordinal.rs
│   │   │   │   ├── interface.rs
│   │   │   │   ├── intersection/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── intersection.rs
│   │   │   │   ├── order/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   ├── item_test.rs
│   │   │   │   │   └── types.rs
│   │   │   │   ├── order.rs
│   │   │   │   ├── ordered_dfs/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   ├── item_test.rs
│   │   │   │   │   └── types.rs
│   │   │   │   ├── ordered_dfs.rs
│   │   │   │   ├── ordered_match/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   ├── item_test/
│   │   │   │   │   │   ├── dispatch/
│   │   │   │   │   │   │   └── test.rs
│   │   │   │   │   │   └── dispatch.rs
│   │   │   │   │   ├── item_test.rs
│   │   │   │   │   └── types.rs
│   │   │   │   ├── ordered_match.rs
│   │   │   │   ├── prefixes/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── prefixes.rs
│   │   │   │   ├── project/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── project.rs
│   │   │   │   ├── rank/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   ├── item_test.rs
│   │   │   │   │   └── types.rs
│   │   │   │   ├── rank.rs
│   │   │   │   ├── render_syntax/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── render_syntax.rs
│   │   │   │   ├── replace/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── replace.rs
│   │   │   │   ├── rows/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── rows.rs
│   │   │   │   ├── select/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   ├── item_test/
│   │   │   │   │   │   ├── native/
│   │   │   │   │   │   │   └── test.rs
│   │   │   │   │   │   └── native.rs
│   │   │   │   │   ├── item_test.rs
│   │   │   │   │   └── types.rs
│   │   │   │   ├── select.rs
│   │   │   │   ├── source_matches/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   ├── item_test.rs
│   │   │   │   │   └── types.rs
│   │   │   │   ├── source_matches.rs
│   │   │   │   ├── span_between/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── span_between.rs
│   │   │   │   ├── span_bounds/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── span_bounds.rs
│   │   │   │   ├── subtree_class/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── subtree_class.rs
│   │   │   │   ├── union/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── union.rs
│   │   │   │   ├── words/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   ├── words.rs
│   │   │   │   ├── worklist/
│   │   │   │   │   ├── item.rs
│   │   │   │   │   └── item_test.rs
│   │   │   │   └── worklist.rs
│   │   │   └── operators.rs
│   │   ├── collections.rs
│   │   ├── concepts/
│   │   │   ├── arguments/
│   │   │   │   ├── types.rs
│   │   │   │   └── types_test.rs
│   │   │   ├── arguments.rs
│   │   │   ├── columns/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── columns.rs
│   │   │   ├── name/
│   │   │   │   └── types.rs
│   │   │   ├── name.rs
│   │   │   ├── ordered_match_groups/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── ordered_match_groups.rs
│   │   │   ├── ordered_match_keys/
│   │   │   │   ├── schema.rs
│   │   │   │   └── schema_test.rs
│   │   │   ├── ordered_match_keys.rs
│   │   │   ├── select_execution/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── select_execution.rs
│   │   │   ├── tokens/
│   │   │   │   ├── types.rs
│   │   │   │   └── types_test.rs
│   │   │   ├── tokens.rs
│   │   │   ├── worklist_lattice/
│   │   │   │   ├── schema.rs
│   │   │   │   └── schema_test.rs
│   │   │   ├── worklist_lattice.rs
│   │   │   ├── worklist_traversal/
│   │   │   │   ├── schema.rs
│   │   │   │   └── schema_test.rs
│   │   │   └── worklist_traversal.rs
│   │   ├── concepts.rs
│   │   ├── constants.rs
│   │   ├── errors.rs
│   │   ├── errors_test.rs
│   │   ├── interface.rs
│   │   ├── schema.rs
│   │   ├── service.rs
│   │   ├── service_test/
│   │   │   ├── schema/
│   │   │   │   └── test.rs
│   │   │   └── schema.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── operator_catalog.rs
│   ├── prepare/
│   │   ├── concepts/
│   │   │   ├── binding/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── binding.rs
│   │   │   ├── demands/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── demands.rs
│   │   │   ├── predicates/
│   │   │   │   ├── schema.rs
│   │   │   │   └── schema_test.rs
│   │   │   ├── predicates.rs
│   │   │   ├── steps/
│   │   │   │   ├── types.rs
│   │   │   │   └── types_test.rs
│   │   │   └── steps.rs
│   │   ├── concepts.rs
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── schema.rs
│   │   ├── schema_test.rs
│   │   ├── service.rs
│   │   ├── service_test/
│   │   │   ├── catalog/
│   │   │   │   └── test.rs
│   │   │   ├── catalog.rs
│   │   │   ├── flows/
│   │   │   │   └── test.rs
│   │   │   ├── flows.rs
│   │   │   ├── growth/
│   │   │   │   └── test.rs
│   │   │   └── growth.rs
│   │   ├── service_test.rs
│   │   ├── types/
│   │   │   └── conversions.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── prepare.rs
│   ├── run/
│   │   ├── concepts/
│   │   │   ├── evaluate/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── evaluate.rs
│   │   │   ├── inputs/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── inputs.rs
│   │   │   ├── keyed/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── keyed.rs
│   │   │   ├── native_keyed/
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test/
│   │   │   │   │   ├── recognition/
│   │   │   │   │   │   └── test.rs
│   │   │   │   │   └── recognition.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── native_keyed.rs
│   │   │   ├── native_tables/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   ├── native_tables.rs
│   │   │   ├── resources/
│   │   │   │   ├── interface.rs
│   │   │   │   ├── service.rs
│   │   │   │   ├── service_test.rs
│   │   │   │   ├── types.rs
│   │   │   │   └── types_test.rs
│   │   │   ├── resources.rs
│   │   │   ├── row_groups/
│   │   │   │   ├── schema.rs
│   │   │   │   └── schema_test.rs
│   │   │   ├── row_groups.rs
│   │   │   ├── writers/
│   │   │   │   ├── service.rs
│   │   │   │   └── service_test.rs
│   │   │   └── writers.rs
│   │   ├── concepts.rs
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── schema.rs
│   │   ├── schema_test.rs
│   │   ├── service.rs
│   │   ├── service_test/
│   │   │   ├── axis/
│   │   │   │   └── test.rs
│   │   │   ├── axis.rs
│   │   │   ├── axis_layout/
│   │   │   │   └── test.rs
│   │   │   ├── axis_layout.rs
│   │   │   ├── binding_schema/
│   │   │   │   └── test.rs
│   │   │   ├── binding_schema.rs
│   │   │   ├── closure/
│   │   │   │   └── test.rs
│   │   │   ├── closure.rs
│   │   │   ├── conformance/
│   │   │   │   └── test.rs
│   │   │   ├── conformance.rs
│   │   │   ├── contract_timing/
│   │   │   │   └── test.rs
│   │   │   ├── contract_timing.rs
│   │   │   ├── cross_kind/
│   │   │   │   └── test.rs
│   │   │   ├── cross_kind.rs
│   │   │   ├── fed/
│   │   │   │   ├── counters/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── counters.rs
│   │   │   │   └── test.rs
│   │   │   ├── fed.rs
│   │   │   ├── graphs/
│   │   │   │   ├── test.rs
│   │   │   │   ├── worklist/
│   │   │   │   │   ├── cycles/
│   │   │   │   │   │   └── test.rs
│   │   │   │   │   ├── cycles.rs
│   │   │   │   │   └── test.rs
│   │   │   │   └── worklist.rs
│   │   │   ├── graphs.rs
│   │   │   ├── held_rows/
│   │   │   │   ├── engine_uses/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── engine_uses.rs
│   │   │   │   ├── retained/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── retained.rs
│   │   │   │   └── test.rs
│   │   │   ├── held_rows.rs
│   │   │   ├── kinds/
│   │   │   │   ├── graph/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── graph.rs
│   │   │   │   └── test.rs
│   │   │   ├── kinds.rs
│   │   │   ├── ordered_existence/
│   │   │   │   └── test.rs
│   │   │   ├── ordered_existence.rs
│   │   │   ├── ordered_match/
│   │   │   │   └── test.rs
│   │   │   ├── ordered_match.rs
│   │   │   ├── prepared_matching/
│   │   │   │   └── test.rs
│   │   │   ├── prepared_matching.rs
│   │   │   ├── provider/
│   │   │   │   └── test.rs
│   │   │   ├── provider.rs
│   │   │   ├── relational/
│   │   │   │   └── test.rs
│   │   │   ├── relational.rs
│   │   │   ├── render/
│   │   │   │   └── test.rs
│   │   │   ├── render.rs
│   │   │   ├── rewrites/
│   │   │   │   └── test.rs
│   │   │   ├── rewrites.rs
│   │   │   ├── shared_index/
│   │   │   │   ├── rows_index/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── rows_index.rs
│   │   │   │   └── test.rs
│   │   │   ├── shared_index.rs
│   │   │   ├── storage/
│   │   │   │   ├── accounting/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── accounting.rs
│   │   │   │   ├── indexes/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── indexes.rs
│   │   │   │   └── test.rs
│   │   │   ├── storage.rs
│   │   │   ├── streaming/
│   │   │   │   ├── combined/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── combined.rs
│   │   │   │   ├── faults/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── faults.rs
│   │   │   │   ├── held/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── held.rs
│   │   │   │   ├── probes/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── probes.rs
│   │   │   │   ├── stages/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── stages.rs
│   │   │   │   └── test.rs
│   │   │   ├── streaming.rs
│   │   │   ├── text_map/
│   │   │   │   └── test.rs
│   │   │   ├── text_map.rs
│   │   │   ├── tree_rows/
│   │   │   │   └── test.rs
│   │   │   ├── tree_rows.rs
│   │   │   ├── worker_contract/
│   │   │   │   ├── graph_reads/
│   │   │   │   │   └── test.rs
│   │   │   │   ├── graph_reads.rs
│   │   │   │   └── test.rs
│   │   │   └── worker_contract.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── run.rs
│   ├── stops/
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   └── types.rs
│   └── stops.rs
└── tests/
    ├── allocations.rs
    ├── bdd.rs
    ├── contracts.rs
    ├── features/
    │   ├── prepare.feature
    │   └── run.feature
    ├── fixtures/
    │   ├── compare/
    │   │   └── affix/
    │   │       ├── case.toml
    │   │       ├── expected.capture
    │   │       └── input.capture
    │   ├── profile/
    │   │   ├── function-file/
    │   │   │   ├── case.toml
    │   │   │   ├── files/
    │   │   │   │   └── function/
    │   │   │   │       └── input.rs
    │   │   │   ├── points
    │   │   │   ├── query.ryoql
    │   │   │   └── stops.json
    │   │   └── inventory
    │   └── run/
    │       ├── dagster/
    │       │   ├── case.toml
    │       │   ├── expected.capture
    │       │   └── input.capture
    │       ├── django/
    │       │   ├── case.toml
    │       │   ├── expected.capture
    │       │   └── input.capture
    │       ├── ruff/
    │       │   ├── case.toml
    │       │   ├── expected.capture
    │       │   └── input.capture
    │       ├── vscode/
    │       │   ├── case.toml
    │       │   ├── expected.capture
    │       │   └── input.capture
    │       ├── word-splits.capture
    │       ├── worklist-cycles.capture
    │       └── worklist.capture
    ├── suites/
    │   ├── allocations.rs
    │   ├── contracts.rs
    │   └── run/
    │       ├── allocations.rs
    │       ├── allocations_suite.rs
    │       ├── contract.rs
    │       └── contracts_suite.rs
    └── support/
        ├── instruments/
        │   └── recorder.rs
        ├── run/
        │   ├── admission.rs
        │   ├── builder.rs
        │   ├── dispatch.rs
        │   ├── feeds.rs
        │   ├── graph_allocations.rs
        │   ├── observed.rs
        │   ├── operations.rs
        │   ├── probes.rs
        │   ├── row_allocations.rs
        │   └── streams.rs
        └── tables/
            ├── builder.rs
            └── fake.rs
```

### Source role ownership

| Concept | Data or contract | Operations and their owner |
|---|---|---|
| `compare` | BoundComparison and SharedExpression retain bound patterns and shared operands. | Bind patterns, evaluate matches and borrow expressions. |
| `kernels` | KernelRun, PreparedStep and Swapped carry execution inputs, prepared state and a replacement kernel. | Dispatch prepared work and implement the catalog traits on these records. |
| `operator_catalog` | SharedItems and SharedRows hold the catalog backing. | Resolve items and row arguments from the backing. |
| `prepare` | LogicalProgram and PreparedProgram own the graph and its prepared metadata. | Build logical nodes, prepare the graph and read its shape, demand, gate and source metadata. |
| `run` | FileBuffers and Groups hold workspace storage and group state. | Open, reset, pack, read and reuse buffers. Maintain indexes and group rows. |

The first tree is the package inventory. Use the [domain role rules](../../PATTERN.md#62-domain-roles-and-operation-ownership)
for each role. The destination columns in [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv) locate implementation and proof.


### Package suites and migration

Apply the [domain test suites](../../PATTERN.md#domain-test-suites) at this package’s PR. Use the destinations below
when an older ledger row or command names the previous target. The named predicates and budgets carry forward.

| Inventory item | Target package location | Required evidence |
|---|---|---|
| `tests/points.rs` | `tests/suites/run/contract.rs` via `--test contracts` | `operators_enters_every_point` checks balanced entries, leaves and outcomes. |
| `tests/allocation.rs` | `tests/suites/run/allocations.rs` via `--test allocations` | `allocations_independent_of_cell_count` compares exact warm counts at N and 4N and retains the 1,000 and 100,000 cell cases. |
| `tests/support/instruments.rs`, `store.rs` | `tests/support/instruments/recorder.rs`, `tests/support/tables/fake.rs` | Preserve the local recorder and row-backed test store. |
| `tests/support/literal.rs`, `run.rs` and `run/*.rs` | `tests/support/run/builder.rs` builds the case inputs. `tests/fit.rs` implements Lookup and TreeRead on its own LocalWords and LocalTree. The executable worker cases use the real file tree and dictionary. | Carry every original named kernel, graph and service case. |
| `benches/performance/{graphs,kernels,services}/bench.rs` | `benches/suites/run.rs`, `kernels.rs` and the implementing service's replay file under `benches/suites/` | Preserve the original timed workload, size pair and denominator. |

Retain `tests/bdd.rs` and both feature files. Keep the profile inventory with its named query, files, points
and stops inputs. Place a `case.toml` beside each captured case, with its real file list and digests.
The `tests/fixtures/run/` replay subject runs through `ryo_replay::Suite::run_corpus_matrix` across the
harness-enforced four-corpus matrix (`django`, `dagster`, `vscode`, `ruff`), restoring authentic build-139
(`2a207464ce`) `project` and `union` inputs and checking resulting shapes, stop decisions, and ordered cell
words against each corpus's independently captured output (`verify-domain-suites.py` validates all four manifests).
Run the Cargo `contracts`, `allocations` and `bdd` targets independently. Preserve the OP_CASE and OP_SCENARIO
identities for the coverage check.

The suite roots register ordinary `#[test]` functions. CI verifies that the expected test names actually pass. Run
the allocation target alone with `-- --test-threads=1` and reset the profiler for each test. TM checks the domain
suite placement and the replay files paired with the production services. Use
`cargo bench -p idiomatic-sh-ryo-operators --bench performance` for the crate-local replay comparison.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.9 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.8 | the crate's build | open |

## 1. Purpose

Operators owns operator evaluation. FileBuffers holds evaluation-local scratch and delegates store operations;
execute publishes answers and project assembles populations.
Prepare each rule in the load dictionary. Prepare the merged graph once per compatible load and target on the owner.
After binding, seed each worker dictionary from the frozen call-level dictionary.
Share shapes, matcher-free selects and their kernel recipes, static file tests and compiled literal patterns.
Workers clone literal patterns at first use. Regex selects and context-dependent records bind at first ask across
files.

## 2. Scope

| In | Out |
|---|---|
| Prepare the graph and reusable recipes; finish worker-dependent records at first ask. | lowering a rule to a logical program: plan's |
| `Run<S>`: make a node for one file, pulling the producers it reads; the file-decided early stop | which rules run on a file (screen's) and the per-file loop (execute's) |
| `OperatorCatalog`: operator names, written words, output shapes (reads that execute nothing) | parsing RyoQL: ryoql's (it reads words through `OperatorCatalog`) |
| `Compare`: bind each function or pattern at the scope of its consumer | path globs over files: outbound/corpus |
| the 34 operator items and 14 function items, crate-private | the store and its tables: outbound/store, through `ryo_table::Tables` |
| the injected kernel set (`Kernels<S>`, `KernelPrepare`) and stops (`Stops<S>`) | a step ledger or any timing of its own: the measuring kit's points |
| `PlanInputs<S>` and `Resources`, the handles execute and project implement | catalog lookup belongs to plan; operators reads stable relation identities |
| private tests of operator behavior with local mocks | a describe method or operator descriptions; main's four plan-time rewrites (decision 17): not built |

## 3. Definitions

| Term | Meaning |
|---|---|
| operator | one step kind of a plan (select, antijoin, closure, ...); `OperatorCall` holds it with typed arguments |
| node | one step of a plan, numbered `PlanNodeId` |
| logical program | `LogicalProgram`: the nodes plan writes, with inputs, emits and holds |
| prepared program | PreparedProgram owns graph, calls, shapes, gates, summaries, scopes, demands and shared recipes. |
| bound record | KernelPrepare reads the immutable graph, written sources, shapes, kind words and dictionary. The owner freezes views, filters, kinds, entries and the equijoin view_key in successful matcher-free recipes. Workers read the shared recipe and bind locally on a miss. |
| kernel | the code that makes one operator's output table from its inputs |
| file buffers | `FileBuffers<S>`: one worker's store, the bound records and first-ask records of one `PreparedProgram`, and the per-node tables for the file being run |
| store | the worker's memory pool for tables, `S: ryo_table::Tables`, opened from an injected `StoreFactory` |
| fill | writing a relation's rows for one file, the first time a kernel, a view or a stop leaf reads it (`PlanInputs::fill`) |
| file-decided stop | a node known empty in the open file without making it (kinds absent, a path test failing, an input known empty, no-row and literal leaves; a leaf fills its relation, its one fill of the file) |
| driver | `RunService` with the `KernelRun` it lends a kernel: build 139's `Exec`, whose calls a kernel makes to pull a producer when it reads it |
| keyed read | a select, antijoin or union with one consumer, read by that consumer's keys instead of made whole, with no memo (keyed.rs) |
| view | a node read in place over its relation's index, lent unmade, made whole only when a reader asks it whole |
| gate input | the one input whose empty answer empties a node before its kernel (the tip's frame gate, section 5.1) |
| `Instruments` | the measuring adapter every constructor takes (domain/measure); `InstrumentsOff` in the product and gate images |
| point | a named place where the crate enters and leaves the measuring adapter (`operators.<name>`) |
| per step | a point entered once per node or kernel run per file; each has a landing gate |
| build 139 | the frozen perf baseline, commit 2a207464c |
| M7, M8, M17 | Demand-driven evaluation, shared preparation and seeded results (upgrades.md sections 2 and 4). |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree, symbols, relations, measure | regex =1.13.1, heck =0.5.0, hashbrown =0.17.1, rustc-hash =2.1.3, num-bigint =0.4.8, unicode-width =0.2.2, thiserror =2.0.20 | programs Load and Bind; execute and project Run; ryoql and plan catalog; plan, kernels and screen Compare | per rule at load, per compatible load and target at bind, per demanded step at run; screen caches grouped globs per linter |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
/// Builds the logical graph, metadata and shareable recipes for an immutable prepared program.
pub trait Prepare: Sync {
    /// Programs lends its load dictionary per rule, or the call dictionary for the owner’s merged language plan.
    /// The caller retains the resulting plan for the load or the call respectively. Record rule shape faults by rule.
    fn prepare(&self, program: &LogicalProgram<'_>, kind_words: &[CellWord], words: &mut impl Intern) -> Result<PreparedProgram, OperatorFault>;
}

/// The second call: makes one node of a prepared plan for one file. Generic over the store at the trait, so no
/// method names a store and the hot path makes no indirect call. Lives in run/interface.rs; execute holds it.
pub trait Run<S: Tables>: Sync {
    /// Makes `node` into `buffers` in build 139's order (below, "How `run` evaluates"): its kernel pulls each producer
    /// it reads when it reads it, filling a relation through `inputs` the first time it is read and reading the file
    /// through `resources`. Returns nothing but a fault: the rows are read with `run::service::rows`. Fails with
    /// `OperatorFault` when a kernel cannot run. Called by execute once per emitted node per file and by project in
    /// the cross-file run; a kernel's own pulls go through its `KernelRun`, not through `run`.
    fn run(&self, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>, inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources) -> Result<(), OperatorFault>;
    /// Exclude incomplete right-side file partitions before selecting the nearest as-of row.
    fn as_of_excluding(&self, plan: &PreparedProgram, node: PlanNodeId, files: &[CellWord], buffers: &mut FileBuffers<S>, inputs: &mut impl PlanInputs<S>, resources: &mut impl Resources)
        -> Result<(), OperatorFault>;
}

/// Reads about the operators that execute nothing: names, written words, output shapes. Lives in
/// operator_catalog/interface.rs; ryoql's parser and plan's typing hold it.
pub trait OperatorCatalog {
    /// Every operator a query can write (34 names, `Join` among them). Static; never fails.
    fn operators(&self) -> &'static [OperatorName];
    /// The output shape of `call` over its inputs' shapes, or `OperatorFault` when the inputs do not fit the call.
    fn shape(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    /// The operator a typed call is; never answers `Join` (a join is lowered into select).
    fn name(&self, call: &OperatorCall) -> OperatorName;
    /// The word a query writes for an operator.
    fn word(&self, name: OperatorName) -> OperatorWord<'static>;
    /// The operator a written word names: `Named`, or `Unknown` for a word no query writes (`base` among them).
    fn find(&self, word: OperatorWord<'_>) -> OperatorLookup;
    /// The steps `call` reads, in the order its sources or step arguments are written, a step read twice named twice
    /// (build 139's `finish_plans::inputs`, moved); plan and `PrepareService` read it. Never fails.
    fn inputs(&self, call: &OperatorCall) -> StepInputs;
}

/// Binds a function to its written literal once, so a pattern is compiled once and tested against every word.
/// Plan, kernels and screen use comparisons; screen injects Compare + Send + Sync into its preparation service.
pub trait Compare {
    /// Binds `function` (one of the eight tests) to `literal`. Returns the bound comparison, or `OperatorFault`
    /// (`InvalidPattern` for a pattern that does not compile, `WrongTest` for a text maker). Called by plan once per
    /// distinct comparison per load, or for shared recipes and worker-dependent tests at their binding scopes.
    fn bind(&self, function: Function, literal: TextBytes<'_>) -> Result<BoundComparison, OperatorFault>;
    /// Compiles the disjunction for one gated match; screen caches each distinct list per linter.
    fn bind_globs(&self, patterns: &[LiteralText]) -> Result<BoundComparison, OperatorFault>;
}

/// The prepare half of the 34 kernels, one item per operator; injected into `RunService` so one kernel can be swapped
/// in the crate's tests. Lives in kernels/interface.rs.
pub trait KernelPrepare: Clone + Send + Sync {
    /// Resolves ordinals, static literals and a pattern recipe from these inputs. The owner freezes matcher-free entries; file-local filters bind at first ask.
    fn prepare(&self, plan: &PreparedProgram, node: PlanNodeId, inputs: &[&Shape], kind_words: &[CellWord], words: &mut impl Intern)
        -> Result<PreparedStep, OperatorFault>;
}

/// The run half of the kernels: computes one prepared step's output table. Store-generic at the trait, as `Run<S>`.
pub trait Kernels<S: Tables>: KernelPrepare {
    /// Runs `step` on `run`, the kernel run lent by the driver itself (`RunService<N, T, M>`, build 139's `Exec`):
    /// the kernel pulls each producer it reads through `run`'s crate-private calls, when it reads it (M7). Writes the
    /// output into the buffers; fails with `OperatorFault` (`WrongOperation` for a step another operator prepared).
    /// Called once per node the driver runs a kernel for (step 7 below).
    fn kernel<N: Kernels<S>, T: Stops<S>, M: Instruments, P: PlanInputs<S>, R: Resources>(&self, step: &PreparedStep, run: &mut KernelRun<'_, RunService<N, T, M>, S, P, R>) -> Result<(), OperatorFault>;
}

/// Build 139's file-decided early stop (`known_empty`), injected into `RunService` so an ablation is a swap, not a
/// switch. Lives in stops/interface.rs.
pub trait Stops<S: Tables>: Send + Sync {
    /// Says whether `node` is known empty in the open file without making it, in known.rs's order: kinds absent, a
    /// path test failing, an input known empty, then emptyprop's no-row and literal leaves (a leaf fills its relation
    /// through `inputs`, the relation's one fill of the file), then an input made empty already. `Empty` answers
    /// before any producer is made; `Proceed` lets `run` go on. Called once per node asked per file; `Proceed` in the
    /// cross-file run.
    fn stopped<P: PlanInputs<S>, R: Resources>(&self, plan: &PreparedProgram, node: PlanNodeId, buffers: &mut FileBuffers<S>, inputs: &mut P, resources: &mut R) -> StopAnswer;
}
```

The store in `KernelRun<'r, D, S, P, R>` implements `Tables`. The run borrows the worker’s `FileBuffers<S>` and publishes its output as an `S::Table` handle.

**How `run` evaluates (M7, decision 11).** `RunService` is build 139's driver (`Exec`, X/finish.rs:1685-1977),
moved as it is. For one node it works in this order (`res_body`, `make_`, finish.rs:1696-1761):

| Step | What answers the node | Build 139 | `RunCounts` |
|---|---|---|---|
| 1 | already in the buffers: its table or lent view (a view whose relation is not filled yet is filled first) | `res_body` :1696-1711 | nothing |
| 2 | the cross-file run's population share, read whole by `full()`, made once | `make_` :1724-1727, population.rs:490-567 | nothing |
| 3 | a view: its relation filled, the view lent unmade | :1728-1731 | nothing |
| 4 | a seeded or constant node (`run::service::seed`, the tip's `run_memo`) | :1732-1734 | nothing |
| 5 | `Stops::stopped` answers `Empty`: `NodeRows::Empty`, no producer made | :1735-1738 | nothing |
| 6 | the gate input, made whole (or its population share read), has no row: `NodeRows::Empty`, no kernel | :1739-1751 | one step run, node made |
| 7 | the node's kernel, through the injected `Kernels<S>` | :1752-1760, `body` :1978 | one step run, node made |

"Node made" sets the node's made mark, kept in the buffers across files (build 139's `exec.made`, never cleared):
`RunCounts.nodes_made` counts the nodes made for the first time in the worker during the file; `step_runs` counts
every counted run.

Closed evaluation disables views, marks nodes constant and retains file-equality tests.
Before closed evaluation protect all carried node IDs, invalidate dependent keyed/union forms and seed the request
populations.
Project calls request_ended() after each request. On rule fault call ended() then request_ended(); discard file
memo, known and indexes; retain visit counters, records and answer pages.
Unrestricted bindings reuse the shared file results. For a binding with local coverage, execute calls
`run::service::with_restricted_frame`. Set aside the shared node results, evaluate with fresh file results in the
same store, release the temporary results and restore the shared frame before returning the closure's result.
On a returned fault, execute clears the restored shared frame and request memo.

The gate input is one input of the node (frame.rs:56-66), in the frame made at the first ask (decision 12); the
screen's `Gate` (`prepare::service::gate`) is a different thing and `run` does not read it:

| Operator | Gate input |
|---|---|
| union | none (a union is empty only when every input is; its kernel reads them) |
| antijoin, intersection, difference, ordered-match, as-of | `left` |
| cycles, closure, follow | `edges` |
| base, select, rows, worklist | none |
| nondistinct group-count with active semi path and present counted first input | none (it reads the select's band rows) |
| every other operator | `from` |

A kernel pulls through its `KernelRun`, whose calls are crate-private (`pub(crate)`) and are build 139's `Exec` calls.
The table lists the pulls only: a moved kernel also reads the driver's first-ask records and helpers (`view`,
`schema`, `sel`, `is_constant`, `empty_rc`, `file_exclusion`, `edge_input`, `hier`, `dom`, `admit`; e.g.
antijoin_kernel.rs:47-55, :127-133), all crate-private on the same driver:

| Call | Build 139 | What it answers | Point | `RunCounts` | Answered by |
|---|---|---|---|---|---|
| `make` | `eval` :1876-1920 | the node made whole in the order above; a view made whole once per file | `operators.run` | as the order; a view made whole: one step run | the injected set |
| `answer` | `res` :1684-1711 | the made table, or a view lent unmade | `operators.run` | as the order | the injected set |
| `probe` | `probe` :1785-1851 | the rows whose column holds a key: the population share by its pieces where `Tables::reach` allows (`Tables::pieces`), else whole; a keyed read, a view by its index, a closure by its adjacency, else made whole and cut by the per-file index | `operators.run` | as the call that answers | as the call that answers |
| `keyed`, `keyed_size` | keyed.rs:80-209 | a select, antijoin or union with one consumer read by its keys, no memo; the size a join judges by | inside `probe` | `keyed`: one step run | the standard item (decision 13) |
| `adjacency` | `lazy` :1957-1976 | a closure's adjacency, made once per file, never the closure whole | `operators.kernel.closure.adjacency` | nothing | the closure item |
| `known_empty` | `known_empty` known.rs:66-97 | whether a producer is known empty, without making it | `operators.stop` | nothing | the injected `Stops<S>` |
| `fill` | `load_fact` :2438-2467 | a relation filled the first time it is read | `operators.fill` | nothing | `PlanInputs::fill` |

Prepare each rule in the load dictionary. Prepare the merged graph once per compatible load and target on the owner.
After binding, seed each worker dictionary from the frozen call-level dictionary.
Share shapes, matcher-free selects and their kernel recipes, static file tests and compiled literal patterns.
KernelPrepare reads the immutable graph, written sources, shapes, kind words and dictionary.
The owner freezes views, filters, kinds, entries and the equijoin view_key in each successful matcher-free recipe.
Workers read the shared recipe and bind locally on a miss.
Workers clone literal patterns at first use. Regex selects and context-dependent records bind at first ask across
files.
Discard failed speculative recipes. Admission schema faults retain step and sources even with zero files.
At admission append `in step {node} over {srcs:?}` to the pattern reason before returning the fault.
At worker-only first ask report the node fault where reached. Preserve admission step/source context
separately.
Resolve slot columns and enumerate all UTF-8 splits in order, matching intervening text literally and respecting
separators.
Require keyed_ok: one consumer, unprotected, nonconstant, nonview, unmemoized; a select needs a mapped output, one
or two distinct nonclosure sources, kernel coverage and no counted flag.
For populations consult can_probe; also apply keyed_size as in keyed.rs. Otherwise make the right whole.
A constant-key lookup still tests secondary conditions on later rows.

**Who can write a kernel (decision 13).** `PreparedStep` and `KernelRun` have no public constructor, reader or
writer, and a kernel's pulls are crate-private, so only this crate's items are kernels. `KernelsService::with` swaps
one operator's kernel for a set this crate makes, in its tests; an edge composes the standard set. A kernel handed a
step another operator prepared answers `OperatorFault::WrongOperation`.

### 5.2 Ports (what the crate needs or implements)

```rust
/// What `run` reads besides its own nodes: one file's relations and the run's carried rows. Implemented by execute
/// (a file) and project (after the last file). Handles, not readers: `run` makes each reader from its store.
pub trait PlanInputs<S: Tables> {
    /// The file's tree, read through `TreeRead`.
    type Tree: TreeRead;
    /// Fills `relation` for this file with what `demand` says is needed (the relation's entry of
    /// `prepare::service::demands`), writing through `buffers` (never the store itself). Called once per relation per
    /// file, the first time a kernel, a view or a stop leaf reads it (the tip's `load_fact`).
    fn fill(&mut self, relation: RelationInput, demand: &Demand, buffers: &mut FileBuffers<S>, words: &mut Dictionary) -> Result<(), OperatorFault>;
    /// The handle of a relation `fill` already filled in this file. Called once per input per kernel run.
    fn facts(&self, relation: RelationInput) -> FactRows<S::Table>;
    /// The rows carried at a frontier place (what crosses between files).
    fn frontier(&self, place: FrontierPlace) -> HeldRows<S::Table>;
    /// A host relation's rows for this request.
    fn hosted(&self, number: HostedNumber) -> HeldRows<S::Table>;
    /// Reads the supplied table at its resolved binding address.
    fn supplied(&self, address: InputNumber) -> HeldRows<S::Table>;
    /// An observed rule's rows bound to an observation place.
    fn observation(&self, place: BoundObservationPlace) -> HeldRows<S::Table>;
    /// The file's tree.
    fn tree(&self) -> &Self::Tree;
    /// Which phase this run is: `File` (with the file's path word) or `AfterLastFile` (with the admitted subjects).
    fn phase(&self) -> RunPhase<'_>;
    /// The bound language's kind words, indexed by the tree's kind code (build 139's `run.kind_sym`); `&[]` in the
    /// cross-file run.
    fn kind_words(&self) -> &[CellWord];
    /// Fixed words permit a cached bitmap; File words change between visits.
    fn field_words(&self) -> FieldWords<'_>;
    /// Resolves the provider override and effective extent at the current file.
    fn native_extent(&self, relation: RelationInput) -> NativeExtent;
    /// Classifies text-bearing kinds; a missing entry omits text.
    fn text_kinds(&self) -> &[TextCarriage];
}

/// What a kernel borrows besides rows: the file's bytes, the worker's dictionary, paths and rendering.
/// Implemented by execute and project.
pub trait Resources {
    /// The text of a path word, for path tests.
    fn path(&self, word: CellWord) -> TextBytes<'_>;
    /// Checks file membership so capture distinguishes a missing file from a present empty path.
    fn capture_path(&self, file: CellWord) -> Result<CapturePath, OperatorFault>;
    /// Identifies the reserved absent symbol, independent of its spelling.
    fn absent_word(&self) -> TextId;
    /// Lends the adapter for the duration of one render step.
    type Render<'a>: RenderRows where Self: 'a;
    /// Acquires the adapter before the kernel enters its row loop.
    fn renderer(&mut self) -> Self::Render<'_>;
    /// The open file's bytes.
    fn source(&self) -> OpenFileBytes<'_>;
    /// The worker's dictionary, lent per kernel run, for words a kernel makes and for a node's bound record at its
    /// first ask.
    fn symbols(&mut self) -> &mut Dictionary;
}

/// Renders successive rows using the provider and dictionaries held for the step.
pub trait RenderRows {
    /// Interns and emits one reached request before pulling the next; returns the first provider or sink fault.
    fn render<'a>(&mut self, requests: impl Iterator<Item = RenderRequest<'a>>, emit: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>) -> Result<(), OperatorFault>;
}
```

Use relation, form and physical ordinals; per-file overrides select Filled, Own or Whole. Text depends on
text_kinds (missing means Omitted). TokenLinks uses provider enumeration in link order through facts/fill.
Fixed field words compile to a code bitmap; File retains wanted words and consults each file’s current code table.
Borrow the sole run dictionary from resources.symbols() for first fill. Propagate the original FillMessage on
demand; a failed stop leaf continues without proving emptiness (emptyprop.rs:237–247).
Plan supplies emit(rule,node,column) and subject(frontier,crossing.subject); merge backwards, using AllRows for
conflicting or non-File subjects.
Screen borrows operator_catalog::service::items, compare::service::expression and operator_catalog::service::arguments for projection, tested
choices and empty literal rows.
Acquire Resources::renderer once before the loop. Call RenderRows::render once with ordered requests and a fallible
sink.
Borrow context; preserve earlier assignments
and stop on first error. RenderRefused preserves the full provider message, unknown context and missing renderer.
Unsupported preserves the numeric reason; NotApplicable skips just its row.

Capture skips NULL, the reserved absent identity and invalid UTF-8. A present empty subject still enters the walk.
Hold the owned CapturePath from capture_path and borrow its bytes across slot interning.
Check file membership separately from the total path lookup. An invalid file faults with `unbound capture file`;
overflow or a missing symbol faults with `unbound capture text`. Compare the widened ID against u64::from(run.count()).
Reuse worker scratch for the active UTF-8 subject across split interning.

A frame gate lends the same reader to the kernel after establishing that the required input is nonempty. The injected Stops policy may probe the provider separately before the frame. Its Empty decision ends the node without entering either the frame gate or the kernel.
The worker prepares each materialized native input projection once for its declared plan position. Empty producer inputs use their declared output shape. A kernel releases its own temporary projections after its readers go out of scope, including when the kernel returns a fault. A Base that publishes its newly projected native table takes over that ownership. Base preserves the owner of its input. Worker-created tables can return to its pool. Provider- or upstream-owned handles are dropped after use, including zero-row loans.
Native keyed reads and seeded closure joins open the driving columns once per projection and use the borrowed cursors across rows. Repeated driver values retain their original multiplicity and order.

Reader overrides select Filled first. TokenLinks needs the provider’s token order. Own stops at own_end for Elements, Edges and Places. An attached child contributes a location only to Whole. Whole reads
all elements. Only Carries uses decoded text or the source spelling; Omitted returns the interned empty word.
Location ordinals address id, file, span, start-line, end-line, start-byte, end-byte, start-column, end-column.
Token ordinals address source, target, link-kind, file, span. Preserve segment-aware reads and attached children.
Only a requested valid location or attachment probe constructs its index. A later probe reuses it.

### 5.3 Factories (how an edge builds it)

```rust
impl<K: KernelPrepare, I: Instruments> PrepareService<K, I> {
    /// Shares the configured kernel set with run, including operator swaps; measures owner preparation.
    pub fn new(kernels: K, instruments: I) -> Self;
}
impl<K: KernelPrepare, T: Send + Sync, I: Instruments> RunService<K, T, I> {
    /// Builds the run from `kernels` (`Kernels<S>` for the run and `KernelPrepare` for each node's bound record at its
    /// first ask), `stops` (`Stops<S>`) and `instruments`; it implements `Run<S>` for every store. Called once by the
    /// edge.
    pub fn new(kernels: K, stops: T, instruments: I) -> Self;
}
impl<I: Instruments> OperatorCatalogService<I> {
    /// Builds the catalog over its static tables, with the measuring kit. Called once by the edge.
    pub fn new(instruments: I) -> Self;
}
impl<I: Instruments> CompareService<I> {
    /// Builds the comparisons over the 14 function items, with the measuring kit. Called once by the edge.
    pub fn new(instruments: I) -> Self;
}
impl<C: Compare + Clone + Send + Sync, I: Instruments> KernelsService<C, I> {
    /// Builds the standard 34 kernels over `compare` (the comparisons each item's prepare binds its tests with), with
    /// the measuring kit. Called once by the edge and handed to `RunService` (decision 20).
    pub fn new(compare: C, instruments: I) -> Self;
    /// Swaps the kernel of one operator for `other`, a set this crate makes, keeping the rest; for the crate's tests
    /// (decision 13).
    pub fn with<X: KernelPrepare>(self, name: OperatorName, other: X) -> Swapped<Self, X>;
}
impl<I: Instruments> StopsService<I> {
    /// Builds build 139's file-decided stop, with the measuring kit. Called once by the edge.
    pub fn new(instruments: I) -> Self;
}
```

### 5.4 Key types

```rust
/// The program plan writes: nodes with their calls and inputs, emits and holds. Built by plan, read by `prepare`.
pub struct LogicalProgram<'p>;
impl<'p> LogicalProgram<'p> {
    /// An empty program.
    pub fn new() -> Self;
    /// Adds a node and answers its id.
    pub fn node(&mut self, node: LogicalNode<'p>) -> PlanNodeId;
    /// Declares the shape of an input that is not a node (a relation, the tree, a frontier, an observation, a host
    /// relation) before a node reads it; without it `prepare` cannot compute shapes.
    pub fn input(&mut self, input: PlanInput<'p>, shape: Shape);
    /// Marks `node` as the emit of `rule`.
    pub fn emit(&mut self, rule: RuleOrdinal, node: PlanNodeId, column: ColumnNumber);
    /// Installs the frontier restriction before preparation merges emitted subjects.
    pub fn subject(&mut self, node: PlanNodeId, scope: SubjectScope);
    /// Keeps `node` made across the file (a node another phase reads).
    pub(crate) fn hold(&mut self, node: PlanNodeId);
    /// The nodes, in order.
    pub(crate) fn nodes(&self) -> &[LogicalNode<'p>];
}

/// The immutable graph, metadata and shareable recipes read by screen, execute and programs.
pub struct PreparedProgram;
// src/prepare/service.rs
/// A node's typed call, so the screen derives its tests from the plan's steps.
pub fn call(prepared_program: &PreparedProgram, node: PlanNodeId) -> &OperatorCall;
/// A node's producer nodes, in input order; with `call` the whole step graph.
pub fn inputs(prepared_program: &PreparedProgram, node: PlanNodeId) -> &[PlanNodeId];
/// The screen's logical gate: which inputs must have a row for the node to answer; `run` reads the frame's one
/// gate input instead (section 5.1).
pub fn gate(prepared_program: &PreparedProgram, node: PlanNodeId) -> &Gate;
/// A node's output shape, computed once in `prepare`.
pub fn shape(prepared_program: &PreparedProgram, node: PlanNodeId) -> &Shape;
/// A node's screening summary (lineage, row failures, its typed test), read by the screen.
pub fn summary(prepared_program: &PreparedProgram, node: PlanNodeId) -> &StepSummary;
/// Whether a node keeps every row or only rows whose subject column is admitted (the cross-file run).
pub fn subject_scope(prepared_program: &PreparedProgram, node: PlanNodeId) -> SubjectScope;
/// What every rule's inputs demand of the file, together.
pub fn demands(prepared_program: &PreparedProgram) -> &[InputDemand];
/// What one rule's inputs demand, so execute fills only what the enabled rules read.
pub fn rule_demands(prepared_program: &PreparedProgram, rule: RuleOrdinal) -> &[InputDemand];
/// The rules a fault refused; the rest of the pack runs.
pub fn refused(prepared_program: &PreparedProgram) -> &[RuleFault];
impl Default for PreparedProgram {
    /// The empty program: no node, no demand, no refused rule. Programs' bind holds it when `Prepare::prepare`
    /// faulted (ledger L63, L72), so every read answers empty and no node is asked.
    fn default() -> Self;
}

/// One worker's store, the bound and first-ask records of one `PreparedProgram`, and per-node tables for the file being
/// run; the store is opened here from the injected factory and ends with the buffers, on that worker. A worker opens
/// one per language it scans (and one for the unclaimed set), beside that language's bound programs, as build 139
/// makes a fresh `Exec::new(&plan)` per reader visit (check_session.rs:990); the cross-file run opens its own.
pub struct FileBuffers<S: Tables>;
impl<S: Tables> FileBuffers<S> {
    /// Opens the worker's store from `stores` with the worker's memory share. Called once per worker and program.
    pub fn open(stores: &impl StoreFactory<Store = S>, share: WorkerShare) -> Self;
    /// A node's rows: `Materialized`, `Empty` or `Absent`; the reader is made once per call and held for a loop.
    pub fn rows(&self, node: PlanNodeId) -> NodeRows<'_, S>;
    /// Clones the handle alone so publication or packing can borrow the buffers mutably.
    pub fn table(&self, node: PlanNodeId) -> NodeTable<S::Table>;
    /// Protects carried inner nodes before their dependent union or keyed forms are reused.
    pub fn protect(&mut self, carried: &[PlanNodeId]);
    /// Delegates comparison of home file, schema, ordered pieces and row values.
    pub fn same_rows(&self, left: &S::Table, right: &S::Table) -> PopulationEquality;
    /// The open file's run and made counts, read by execute before `ended()`.
    pub fn counts(&self) -> RunCounts;
    /// Seeds a node's result from a reuse memo, so the node is not made again (M17).
    pub fn seed(&mut self, node: PlanNodeId, table: S::Table);
    /// Lends fresh file results in the same store and restores the shared results after the restricted binding.
    pub fn with_restricted_frame<R>(&mut self, evaluate: impl FnOnce(&mut Self) -> R) -> R;
    /// Ends the file: releases its tables and resets its per-file state. Called by execute once per file.
    pub fn ended(&mut self);
    /// Prepares a fill's shape in the worker's store.
    pub fn prepare(&mut self, shape: &Shape) -> S::Prepared;
    /// A fill's writer in the worker's store, finished by the caller.
    pub fn write(&mut self, prepared: &S::Prepared, rows: RowCount) -> S::Writer;
    /// A table kept past the file, written at exactly its room (build 139's `Table::retained`).
    pub(crate) fn write_retained(&mut self, prepared: &S::Prepared, rows: RowCount) -> S::Writer;
    /// Opens a language fill's `Filler`, handed to the language; the word map is installed on the first eligible whole bind.
    pub fn write_filled(&mut self, prepared: &S::Prepared) -> S::Filler;
    /// Validates every column length before publication or symbol binding.
    pub fn filled(&mut self, filler: S::Filler) -> Result<S::Validated, TableError>;
    /// Lends full-width raw words for ordered extent validation.
    pub fn raw<'t>(&self, slot: &'t S::Validated) -> impl TableColumns + Copy + 't + use<'t, S> where S: 't;
    /// Installs the map once at the first eligible whole symbol column.
    pub fn bind_words(&mut self, slot: &S::Validated, make: impl FnOnce() -> WordMap);
    /// Shares the validated slot after binding succeeds.
    pub fn bound(&self, slot: &S::Validated) -> S::Table;
    /// Opens just the prefix so extend can adopt each computed or constant tail.
    pub fn write_prefix(&mut self, shape: &S::Prepared, source: &impl StoredRead) -> S::Writer;
    /// A keyed reader borrowing its table, independent of the buffers.
    pub fn read<'t>(&mut self, table: &'t S::Table) -> S::Reader<'t> where S: 't;
    /// A rule's answer rows, written once by execute, typed, straight into the packed rows (M1; build 139's `typed`).
    pub fn write_answers(&mut self, prepared: &S::Prepared, rows: RowCount) -> S::AnswerWriter;
    /// A file's share of the project population, or the cross-file run's joined blocks, as a table of the step's
    /// prepared shape (M5); a piece of another shape is `TableError::ShapesDiffer`, zero pieces an empty table; a
    /// `TableError` is project's to answer.
    pub fn population(&mut self, prepared: &S::Prepared, packed: &[&S::Packed]) -> Result<S::Table, TableError>;
    /// Gives a table's columns back to the worker's pool.
    pub fn release(&mut self, table: S::Table);
    /// Clears the constant memo at the end of a request (build 139's `release_request`); called by project after each
    /// request of a job and by execute after a rule's fault in a file. The bound records stay.
    pub fn request_ended(&mut self);
}
// FileBuffers implements PackTables by forwarding sequential columns and representation packing to its worker store.
// It exposes no raw store handle and owns no transfer numbering.


/// A bound comparison: a pattern or literal compiled once in `bind`.
pub struct BoundComparison;
// src/compare/service.rs
/// Tests one word and keeps no answer (the kernels' answers per `TextId` are the answer pages in `FileBuffers`).
pub fn holds(bound_comparison: &BoundComparison, text: TextBytes<'_>) -> PredicateOutcome;

/// The steps a call reads, in written order, as `OperatorCatalog::inputs` answers them (build 139's `Vec<StepNumber>`).
pub struct StepInputs(pub Vec<StepNumber>);

/// One operator call with typed arguments; the one list of the 34 operators, generated with `OperatorName`.
pub enum OperatorCall {
    /// A select: sources, columns and a condition per source.
    Select(SelectArguments),
    /// An antijoin: left rows with no partner on the right.
    Antijoin(AntijoinArguments),
    /// A union of input steps.
    Union(UnionArguments),
    // .. the other 31 operators, each with its argument struct as listed in api.txt.
}

/// An antijoin's arguments, the tip's fields: plan writes each input by step number and each column by name.
pub struct AntijoinArguments {
    /// The step whose rows are kept.
    pub left: StepNumber,
    /// The step whose rows knock left rows out.
    pub right: StepNumber,
    /// The left key columns.
    pub left_on: Vec<ColumnName>,
    /// The right key columns, matched in order.
    pub right_on: Vec<ColumnName>,
}

/// What a `where` or `extend` holds; plan writes it, the kernels evaluate it.
pub enum PlanExpression {
    /// A column of the step's input.
    Column(ExpressionColumn),
    /// A constant.
    Literal(PlanConstant),
    /// A comparison of two expressions.
    Compare(RowComparison),
    /// A function call, naming a `Function`, never a text.
    Call(FunctionCall),
    // And, Or, Not and the rest, as listed in api.txt.
}

/// The owned output lets publication use the same mutable buffers immediately after run.
pub enum NodeTable<T> {
    /// No evaluation reached this node.
    Absent,
    /// The node completed without materializing a table.
    Empty,
    /// A cheap handle to the original output; the store retains its backing.
    Materialized(T),
}

/// A node's rows as the buffers hold them.
pub enum NodeRows<'b, S: Tables + 'b> {
    /// The node made a table; this is the store's reader of it.
    Materialized(S::Reader<'b>),
    /// The node ran, or its gate emptied it, and answered no row; no table was made.
    Empty,
    /// The node was not run in this file.
    Absent,
}

/// Which rows a node keeps in the cross-file run; two cases instead of an `Option`.
pub enum SubjectScope {
    /// Every row.
    AllRows,
    /// Only rows whose subject in this column is admitted.
    AdmittedBy(ColumnNumber),
}

/// Why an operator call cannot be prepared or run; each variant preserves its diagnostic and evaluation point.
pub enum OperatorFault {
    /// A parameter or literal the call needs was not bound.
    Unbound,
    /// A pattern that does not compile, with the regex crate's reason.
    InvalidPattern {
        /// The pattern as written.
        pattern: LiteralText,
        /// Why it does not compile.
        reason: RegexReason,
    },
    /// FitsRendered encountered invalid source bytes before reading its first row.
    SourceNotText,
    /// Rows rejected the next literal before interning any of its cells.
    LiteralRowWidth,
    // Other cases follow api.txt.
}
```

FitsRendered validates UTF-8 before iterating rows. SourceNotText displays `a source that is no text`.
Rows checks width before interning cells in each row. LiteralRowWidth displays `literal row width`.
A stop leaf borrows resources.symbols() for its first fill. A refused fill can be retried. Once fill succeeds, subsequent reads in the same file ask the provider for its handle even if an earlier loan was refused or its width was wrong. File end resets that relation.
Successful fills remain available for the rest of that file. FileBuffers retains prepared records per compatible group.
PlanInput::Catalog and TreeInput carry the canonical relation and Catalog::number_of slot beside the mapped address.
prepare::service::sources preserves written operand order. Refusals and rule demands preserve the dense emit ordinal.
File-to-run translation reuses the cached prefix by identity, including ordinary base words.
The SDK spelling caller uses OperatorCatalog::word. Stop outcome constants live in run/types.rs.
The local literal helper uses LogicalProgram and Prepare to build one node and one emit directly from the supplied
RowsArguments and rule.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-OPERATORS-1 | Preparation MUST share the section 4 records once per compatible load and target. Remaining records MUST bind once per worker at first ask and persist across files. | tests `graph_specific_shared_recipes`, `first_ask_records_as_build_139`, `bad_pattern_faults_in_the_files_that_reach_the_node`, `prepared_program_is_send_sync` |
| REQ-OPERATORS-2 | `run` MUST make only what is read, as build 139's `Exec::eval`: a kernel pulls each producer it reads when it reads it, a producer no kernel reads stays `Absent`, an eligible keyed antijoin probes its right side by the left's distinct keys without making it whole, and a node `Stops` empties MUST answer before any producer is made and make no table; in the cross-file phase it MUST make no node a view and mark every node constant (build 139's `closed_inputs`), `run::service::request_ended` MUST clear the constant memo, and the tree's kind and field codes MUST be read as words through `PlanInputs::kind_words`/`field_words`. | tests `stop_and_gate_answer_before_the_kernel`, `producer_not_read_is_absent`, `keyed_antijoin_does_not_make_its_right_whole`, `stops_kinds_absent`, `file_path_mismatch_stops_only_the_open_file`, `stops_no_rows_leaf`, `stops_literal_absent_leaf`, `one_path`, `proceeding_stops_keep_findings`, `cross_file_phase_makes_no_view_and_marks_constants`, `request_ended_clears_the_constant_memo`, `kind_and_field_words_come_from_plan_inputs` |
| REQ-OPERATORS-3 | Each relation MUST be filled at most once per file, the first time a kernel, a view or a stop leaf reads it, with the plan's demand for it, written into the worker's store through the buffers. | tests `fill_once_per_relation_per_file`, `stops_no_rows_leaf`, `stops_leaf_order` |
| REQ-OPERATORS-4 | Each operator MUST have one definition (name, arguments, columns, screening summary, code) in one item directory (`operator_catalog/collections/operators/<name>/`); no operator MUST ever be chosen by matching text. | tests `every_name_round_trips`, `shape_from_inputs_only`, `text_maker_refused_as_a_test`; Tastemaker `operator-meaning-once` |
| REQ-OPERATORS-5 | Tables MUST be made in the store `run::service::open` makes, on the worker's thread, from the injected factory; the store ends with the buffers; nothing MUST be read or kept outside the call. | tests `file_buffers_keep_their_tables_on_the_worker`, `allocations_independent_of_cell_count` |

## 7. Behaviour

```gherkin
Feature: owner preparation and worker binding
  Scenario: two workers use a shared literal pattern
    Given one merged language plan with a valid literal pattern
    When two workers reach its regex select
    Then each clones the compiled pattern and completes the select once across its files

  Scenario: distinguish admission and first-ask faults
    Given a malformed literal select regex needed by admission schema
    When no file is admitted
    Then the rule is refused with its step and sources
    Given a failed speculative recipe outside that schema path
    When a worker first asks for its node
    Then that rule faults in the reaching file

  Scenario: a text maker is refused as a test
    Given Compare::bind asked to bind the text maker pascal as a test
    When bind is called
    Then it answers OperatorFault::WrongTest, and Function names no other function

  Scenario: a rule's fault refuses only that rule
    Given a program whose node for one rule faults
    When prepare is called
    Then refused names that rule and every other rule's nodes are prepared

Feature: run a node for one file

  Scenario: a node the file alone empties
    Given a node whose kinds are absent from the open file
    When run is asked for the node
    Then Stops answers Empty before any producer is made
    And the node's rows are NodeRows::Empty and no table is made

  Scenario: an empty gate input ends the node before its kernel
    Given an antijoin whose left is made with no row in the file
    When run is asked for the antijoin
    Then it answers NodeRows::Empty, adds one step run and enters no kernel
    And its right side is NodeRows::Absent

  Scenario: producers are pulled
    Given an emitted node that reads two producers
    When run is asked for the emitted node
    Then each producer is made at most once, when its reader's kernel asks for it
    And a producer the kernel does not read stays NodeRows::Absent

  Scenario: the keyed antijoin probes its right side
    Given an antijoin whose right side is an eligible select with one consumer and a mapped key
    When run is asked for the antijoin
    Then the right side is read by the left's distinct keys and is not made whole
    And the rows equal those of the run with the right side made whole

  Scenario: the cross-file phase makes no view
    Given a FileBuffers opened for the cross-file run and inputs answering RunPhase::AfterLastFile
    When run is asked for a select over a view-able relation with a file-equality test
    Then no node is made a view, every node is constant, and the file-equality test is kept
    And request_ended clears the constant nodes before the next request

  Scenario: after a fault the next rule runs
    Given a rule whose node faults in a file
    When execute calls ended then request_ended and asks the next rule's node
    Then the next rule's rows equal build 139's and the faulted node's bound record is kept

  Scenario: a relation is filled once
    Given two steps that read the same relation in one file
    When both are run
    Then PlanInputs::fill is called once for that relation

  Scenario: a stop leaf's fill is the relation's one fill
    Given a node over a relation with rows, whose no-row leaf Stops checks
    When run is asked for the node
    Then the leaf fills the relation and the kernel reads it filled, with no second fill

  Scenario: a swapped kernel
    Given KernelsService::new(C, I).with(OperatorName::Select, other), handed to RunService::new
    When a select node is run
    Then other answers it and every other operator runs the standard kernel

  Scenario: stops that always proceed
    Given a stops value that always answers Proceed
    When the crate's fixture programs run
    Then the findings are the same as with StopsService

Feature: the catalog and comparisons

  Scenario: every name round-trips
    Given OperatorCatalogService
    When word and then find are called for each of the 34 written names
    Then find answers Named with the same name; base and an unknown word answer Unknown

  Scenario: a call's input steps
    Given a select over steps 2 and 0 and a union of step 1 with itself
    When inputs is asked of each
    Then it answers 2, 0 for the select and 1, 1 for the union

  Scenario: a comparison holds
    Given Compare::bind(glob_any, "*.src") answering a BoundComparison
    When holds is asked of a matching and a non-matching word
    Then it answers the two outcomes

Feature: measuring points

  Scenario: every point entered and left
    Given every service built with LocalInstruments
    When the crate's fixture programs run
    Then each of the 12 operators points is entered and left

  Scenario: unchanged results with no measurements
    Given every constructor handed the test-local no-op Instruments
    When the contract runs
    Then every contract row still passes
```

## 8. Performance

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| perf row 16: scalar test pushed into the scan | select item | `SelectArguments` keeps a condition per source; bound at the node's first ask |
| row 21: literal glob compiled once on the owner, answer reused per interned subject (57.226 to 36.237) | compare/bound_comparison in the node's bound record; the answer pages in `FileBuffers`, kept by `ended()` | Owner compiles the literal pattern; a worker clones it at first use and caches answers per TextId. |
| row 22: columns and indexes set up once per file version; symbol tests bound once | `FileBuffers` per-file indexes, reset by `ended()` | `PlanInputs::facts -> FactRows<S::Table>`, `tree()` |
| row 30: equijoin bound once per shared matcher-free recipe, otherwise at worker first ask; joins read base views | select item | owner completion for matcher-free recipes; worker first ask for local misses; `PlanInputs` readers in place |
| row 32: static filters compiled once per shared recipe; file-local filters at worker first ask; row-id lists borrow the provider's index | select item | owner completion for matcher-free recipes; worker first ask for local misses; the table's `TableRead::rows_of` (a borrow) |
| row 36: every step made whole once per file, except a step its one consumer reads by key (keyed.rs:3-10) | `run/service.rs` and `KernelRun`, `FileBuffers` until `ended()` | `Run::run`; `fill` once per relation per file |
| row 41: known-empty before the step bracket; flat per-node data | the frame and need records, made at first ask and kept in `FileBuffers`; `StopsService` | the frame's gate input, `empty_when`, `Stops<S>` |
| row 42: union and antijoin kernels; no system call per step | union, antijoin items; scratch in `FileBuffers` | `KernelPrepare::prepare`, `Kernels::kernel` |
| row 43: two select kernels | select item | owner recipe where shareable; complete the live record at first ask |
| row 23: subject scope | `prepare::service::subject_scope` | `subject_scope`, `AdmittedSubjects` |
| row 3 (shared with languages and language): general relation forms in place of language-only ones | the fill's demand | `Demand`, `PlanInputs::fill` |
| row 35 (shared with screen and plan): step summaries decide pairs | `prepare::service::call`, `summary`; `OperatorCatalog::inputs` | `call`, `inputs`, `StepSummary` |
| rows 12, 20, 25, 37, 38 (shared with execute, plan, programs, store, screen): fill on first use, one shared plan, typed plan, pools, empty-run propagation | `PlanInputs::fill` is a pull; constant nodes kept in `FileBuffers`; typed `LogicalProgram`; store opened in `FileBuffers`, released at `ended()`; `Gate` per node | `PlanInputs::fill`, `run::service::seed`, `LogicalProgram`, `NodeRows::Empty` |
| row 13: frozen prepared set shared by every worker | `PreparedProgram: Send + Sync` | `PreparedProgram` |
| Upgrade 2: one lowering and merged graph | prepare once per rule at load and per call/language | Python startup and one-worker CPU; fastapi 544,088,380 Ir, zero-file expansion 272,001 calls |
| Upgrade 4: share prepared records | matcher-free recipes, static tests and literal patterns | fastapi six shards 412 bindings, six vs one within G1; ten-worker prep 0.351 CPU-s; eight benches wall, CPU and heap |
| Upgrade 6: retain the dense/sparse algorithm in ryo_table::row_lookup::service::IndexBuilder::build | reuse worker postings; direct reads build nothing | fastapi one-worker CPU; count calls and price against 548,984,111 Ir / 109,162 calls, target about 391 M Ir |
| row 47 (room only): release after last reader | released at `ended()` as build 139 does | `run::service::ended` |

| Mechanism it must not change | Why |
|---|---|
| M7: `run` evaluates as `Exec::eval`: producers pulled inside a kernel when read, keyed probes, `make_`'s order of stop and gate | build 139's evaluation order and its measured cost (sheet 7a) |
| M8: shared graph and recipes on the owner; remaining records at worker first ask | upgrades.md sections 2 and 4, decision 18 |
| M17: `run::service::seed` | constant nodes kept for the file |
| M6 is removed: no `column_into` | Tables::each_key traverses sorted distinct left key values; one store-owned handle enters one recursive probe after the borrow ends. |
| M25 (KEEP): variant C readers, cursors, prepared shapes and `distinct` on the hot path | S1 is pending. Pair equivalent G1 arms before claiming a measured result. |
| M39 (RELOCATE): each operator's screening meaning | operators' `Gate` and `StepSummary` carry the operator's part; the screen keeps its witness algebra |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| instructions in `ryo_operators` and the program total (Callgrind exclusive Ir, median of 3) | fastapi, dagster, hono, ripgrep, root | +0.2% or less |
| allocator calls | same five workloads | +0.5% or less per workload |
| every per-step point (`operators.kernel.<word>`, `operators.run`, `operators.stop`, `operators.fill`, `operators.kernel.antijoin.probe`, `operators.kernel.select.band`, `operators.kernel.closure.adjacency`, `operators.render`) | fastapi, dagster | +0.2% instructions or less against build 139 on fastapi and dagster, with InstrumentsOff |
| one-worker CPU: fastapi 1.990 CPU-s (NF 1.67%), Django 8.195 (1.30%), pandas 10.260 (1.85%), dagster 18.167 (0.75%), hono 0.749 (1.55%), vite 1.327 (0.49%), ripgrep 0.394 (1.64%), clap 0.462 (2.34%) | build 139 median, re-measured in the same window | `median(new) <= median(build 139) x (1 + NF)` |
| ten-worker wall: fastapi 807.1 ms (3.95%), Django 1,898.9 (1.90%), pandas 2,141.9 (2.58%), dagster 4,385.3 (1.15%), hono 189.6 (5.32%), vite 328.7 (10.55%), ripgrep 117.7 (8.84%), clap 129.2 (16.36%) | same | same rule |
| peak heap, one worker: fastapi 240.0 MiB, Django 386.1, pandas 361.3, dagster 419.3, hono 94.2, vite 97.6, ripgrep 95.5, clap 67.9 (NF 0.00% each) | same | same rule |
| peak heap, ten workers: fastapi 704.8 MiB (0.52%), Django 1,411.6 (1.18%), pandas 1,337.6 (0.07%), dagster 1,492.5 (0.19%), hono 305.9 (1.98%), vite 330.8 (1.24%), ripgrep 285.4 (1.50%), clap 249.5 (0.20%) | same | same rule |
| warm rerun and one edit (brief.md section 2 lists each cell and floor) | same | same rule |
| findings | the twelve workloads; the reference linters' parity: cases 12,770 of 13,167, 2,644 of 2,687, 1,015 of 1,015 | unchanged |
| test-only symbols in the release images | 0 | 0 `Crossings`, `CountingStore`, `CountingAllocator`, `profile_tools`, `LocalInstruments` symbols |

S1 prices one store-owned key traversal and one batched antijoin probe on fastapi and dagster.
Use all-unique keys and repeated keys with differing non-key columns, in paired G1 arms.
The shared prepared set contributes to the ten-worker targets in upgrades.md section 4.

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `PrepareService::new` | K: KernelPrepare, I: Instruments | edges hand the configured set to prepare and run; Load and Bind hold Prepare |
| `RunService::new` | `K` (`Kernels<S>` for the run, `KernelPrepare` for each first-ask bound record), `T` (`Stops<S>`), `I: Instruments` | the edges; execute holds `Run<S>`; project runs the cross-file program through `Run::run` |
| `OperatorCatalogService::new` | `I: Instruments` | the edges; ryoql and plan hold `OperatorCatalog` |
| `CompareService::new` | `I: Instruments` | edges hand comparisons to plan, kernels and screen; screen caches bind_globs by list per linter |
| `KernelsService::new` | `C: Compare + Clone + Send + Sync` (the comparisons), `I: Instruments` | the edges; handed to `RunService::new` |
| `KernelsService::with`, `kernels::service::with` | the operator and the kernel set that answers it, a set this crate makes | the crate's tests (decision 13) |
| `StopsService::new` | `I: Instruments` | the edges; handed to `RunService::new` |

Every collaborator is a generic parameter, never `dyn` (only `&mut dyn TableFill`, the fill sink, is allowed).

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store | opened in `FileBuffers` from the injected `StoreFactory`; `FileBuffers::store` is `pub(crate)` |
| the kernel set, the comparisons, the stops | `K`, `T` through `RunService::new`, `C` through `KernelsService::new` |
| a clock, a scheduler, another crate's service, a global or `static` mutable, a `OnceLock`, a file | none needed |
| a measuring kit, a tool, `ryo_profile`, a step ledger | `I: Instruments` through every constructor |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| the `sw!` macro, `VEC_OLD_UNION`, `VEC_OLD_ANTIJOIN`, `VEC_OLD_SELECT` | one path |
| `VEC_STEP_TIME` (`step_clock`) | the kit at `operators.kernel.<word>` |
| `VEC_EMPTY_WHY` | dead at build 139 (`timed_body` reads it under `if false`, finish.rs:1768): not carried |
| `VEC_NO_KNOWN`, `VEC_NO_EMPTYPROP`, `VEC_NO_FILECONST` at the file-decided stop | the injected `Stops`: a stops value that always answers `Proceed` reproduces that ablation by swap; their reads inside kernels (keyed.rs:99, :174, :179; `VEC_NO_FILECONST` at filter_order.rs:44, through `filter_order::file_fails`, which select_kernel.rs:454, :504, :588 call) take the unset side |
| `VEC_NO_SEMI`, `VEC_NO_KEYED_READ`, `VEC_NO_KEYED_JOIN`, `VEC_NO_AXISWALK`, `VEC_ESEL_NO_ZERO`, `VEC_ESEL_NODES` (select_kernel.rs:595), `VEC_EAGER_VIEW`, `VEC_NO_FACTVIEW` | one path: the unset side |
| text dispatch on an operator's name (`Exec::step`, `visit_slots`, `frame::Op`) | the generated match over `OperatorCall` in `KernelsService` |

Operators declares no Cargo features. All test code stays private to its test and benchmark targets.

| Measuring point | Where | Rows in / out |
|---|---|---|
| `operators.prepare` (`Prepare`) | around one `prepare` call | yes: logical nodes in, prepared nodes out |
| `operators.prepare.<word>` (`PrepareStep`), per prepared step | owner recipe or worker first ask; fastapi and dagster InstrumentsOff Ir ≤ reference × 1.002 | no |
| `operators.compare.bind.<function>` (`Bind`) | `CompareService::bind` | no |
| `operators.catalog.shape` (`Shape`) | `OperatorCatalogService::shape` | no |
| `operators.run` (`Run`), per step | around a node asked of `run`, and around each node a kernel makes, answers or probes through `KernelRun` (build 139's ledger entered `res`, `eval`, `probe`) | yes: the node's rows out (a probe's rows) |
| `operators.stop` (`Stop`), per step | around one `Stops::stopped` | no; `StopsService` reports each `Empty` and `Proceed` through `Instruments::outcome` at `operators.stop` |
| `operators.fill` (`Fill`), per step | around `PlanInputs::fill` | yes: the filled relation's rows out |
| `operators.kernel.<word>` (`Kernel`), per step | around `Kernels::kernel` in the run driver | yes: rows in are the rows of each input the kernel read whole or by key (a view read in place and an adjacency count none), the node's rows out |
| `operators.kernel.antijoin.probe` (`Probe`), per step | inside the antijoin item, with the kit `KernelsService` hands it, per antijoin run | no |
| `operators.kernel.select.band` (`Band`), per step | inside the select item, with the same kit, per select run with a probed side | no |
| `operators.kernel.closure.adjacency` (`Adjacency`), per step | inside the closure item, with the same kit, per closure node per file | no |
| `operators.render` (`Render`), per step | inside the render-syntax item, with the same kit, per render-syntax run | no |

The points are one crate-private enum, `OperatorsPoint` (`run/types.rs`), with `From<OperatorsPoint> for PointName`.

Places with deliberately no point: operator word lookup (`find`, `word`; per token); expression evaluation (per row);
function calls (14 functions; per row); a bound test's answer page in `FileBuffers` (per element); the select row
filter (per row); the antijoin knock-out (per row); interning a word inside a kernel (per token). All are measured out
of
process, by crate.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | is `run` generic over the store, with the store in the worker's buffers | `Run<S>`, generic at the trait; the store lives in the worker's `FileBuffers`, opened from the injected factory | Accepted | no table type in the contract, no indirect call per input, tables freed on the worker that made them |
| 2 | are the two calls the whole contract | yes: shape, gate and screening are reads of `PreparedProgram`, with `OperatorCatalog` and one compare call beside them | Accepted | the other reads execute nothing |
| 3 | two "plans" (main's `PlanUseCase::plan` beside the `plan` crate) | renamed `Prepare::prepare` and `PreparedProgram` on every listing | Made | one name per concept |
| 4 | the `derived` crate (ordering and views for three operators) | folded into closure, cycles, ordered_dfs and ordered_match, its three promises carried as tests; the fault gets two typed cases | Accepted | it served only those operators; the fault names no other crate |
| 5 | operators importing `relations` | Plan supplies the canonical Relation and stable slot on catalog and tree sources, beside their mapped runtime address. | Made | owner preparation reads the stable catalog identity and slot carried beside the runtime address |
| 6 | main's `PlanInputs::roots` and `Candidates` | replaced by the tree input (`PlanInput::Tree` read through `TreeRead`) | Made | one way to read the tree |
| 7 | where `RewritesItem` (main's plan-time rewrites) lives | `prepare/collections/rewrites/`, the concept that runs them, when they are built (not in this build: decision 17) | Accepted | the domain design places a collection with the concept that runs it |
| 8 | a step's inputs and its output share one store | the inputs hand over handles and the run makes its readers; `fill` takes the buffers that hold the store | Accepted | nothing aliases the store |
| 9 | the step ledger writing a file from this domain crate | moot: the ledger is dropped; the measuring kit's points replace it (profiling.md section 7) | Accepted | no I/O in the domain |
| 10 | `FileBuffers::store` lending the worker's store to its owner | no lend: the store enters only through the injected `StoreFactory`; `store` is `pub(crate)`; callers use the buffers' `prepare`, `write`, `read`, `write_answers`, `PackTables::columns`, `PackTables::pack`, `population`, `release` | Accepted | owner: "that should be DI'd in"; check-di.py passes with no way around it |
| 11 | how `run` evaluates and what a kernel pulls through (S6) | build 139's driver moved as it is: `make_`'s order (made, population, view, seed, `Stops`, the one gate input, the kernel); a kernel pulls each producer when it reads it through `KernelRun`'s crate-private calls on the driver (`RunService<K, T, I>`): make, answer, probe, keyed, adjacency, known-empty, fill; `Stops::stopped` takes `&mut` inputs and the resources, since a leaf fills and a path test reads the path | Made | M7 (REVERT): build 139's evaluation order and early exits, with no mechanism invented |
| 12 | when the graph-dependent records are made (frame, consumers, view, keyed and union forms, antijoin view key, need records, empty answers) | outside the successful shared matcher-free recipe, at first ask by the driver, kept in the worker's `FileBuffers` across files, as build 139's `Exec` and `Plan` keep them (finish.rs:491-505, :1220-1250); the emitted set when the buffers first see the program (finish.rs:1300); a fault is met in the file that reaches the node | Made | build 139's first-ask preparation moved as it is (mechanisms.md M8, REVERT); `RunService` is shared (`Run<S>: Sync`, `run(&self, ..)`), so the worker's state is its buffers |
| 13 | who can write a kernel, and who answers a keyed read | only this crate's items: `PreparedStep` and `KernelRun` stay opaque, `with` swaps in the crate's tests; a keyed read runs the standard item, as build 139's `keyed` calls the select, antijoin and union forms directly; a step another operator prepared answers `WrongOperation` | Made | the kernels' pulls are crate-private; no public surface for them in this build |
| 14 | the meaning of the 14 functions | build 139's arms of `call` (finish.rs:4180-4278; `numeric_gte` and `float_text_gte` compare as f64); main's family items give the shape, and a main case row on which build 139 answers otherwise is restated to build 139's answer | Made | answers equal build 139's on every workload by construction; main's exact integer ordering is a later change |
| 15 | how the render-syntax kernel uses `Resources::renderer` and `RenderRows::render` | Acquire Resources::renderer once before the loop. Call RenderRows::render once with ordered requests and a fallible sink. Borrow context; preserve earlier assignments and stop on first error. | Made | the ordered stream keeps immediate interning and first-error order (finish.rs:2352–2365) |
| 16 | how plan reads a call's input steps (S7) | SetArguments and WorklistArguments retain written_inputs: first position, last value for duplicates; graph slots are sorted separately. | Made | one definition, read by plan and by prepare; build 139 has no renumbering of a call's steps here |
| 17 | main's four plan-time rewrites (existence_probe, keyed_select, ordered_existence, tree_probe) | not built in this build; their files stay on main | Made | build 139 rewrites nothing at prepare (its equivalents are plan's existence marks and the run-time keyed read); main's rewrites read the left-behind `Lowering` |
| 18 | when each node's bound record (bound tests, compiled patterns, interned literals, filters, join keys) is made | Share shapes, matcher-free selects and their kernel recipes, static file tests and compiled literal patterns. Workers clone literal patterns at first use. Regex selects and context-dependent records bind at first ask across files. Discard failed speculative recipes. Admission schema faults retain step and sources even with zero files. | Made | D1, the code’s way for worker records; owner D7 for shared records, “we want the best of all” |
| 19 | the cross-file phase and the end of a request | Before closed evaluation protect all carried node IDs, invalidate dependent keyed/union forms and seed the request populations. On rule fault call ended() then request_ended(); discard file memo, known and indexes; retain visit counters, records and answer pages. | Made | a reading of the code: build 139's `closed_inputs` (session.rs:44-56, finish.rs:1316-1319, :1606-1607) and `release_request` (batch.rs:857, closed_workers.rs:304, check_session.rs:1579, :1596) |
| 20 | who holds the comparisons once binding is at first ask | PrepareService::new(K,I) and RunService::new(K,T,I) use the same configured kernels holding Compare. | Made | structure: the driver that binds at first ask (decision 18) reaches the comparisons through the kernel set it holds, handed in through `new` |
| 21 | how the driver turns the tree's kind and field codes into words | Use relation, form and physical ordinals; per-file overrides select Filled, Own or Whole. Text depends on text_kinds (missing means Omitted). TokenLinks uses provider enumeration in link order through facts/fill. Fixed field words compile to a code bitmap; File retains wanted words and consults each file’s current code table. | Made | a reading of the code: build 139's `run.kind_sym`/`run.field_sym` and `kind_codes` (check_session.rs:891, finish.rs:924, :3507-3515) |
| 22 | the type of a render refusal's reason | `RenderOutcome::Unsupported(RenderReason)` and `OperatorFault::UnsupportedRender { context: RenderContext, reason: RenderReason }`, printed `unresolved render in {context}: {reason}`; `opaque RenderReason` is this crate's type, which the language fills from relations' `UnknownReason(u8)` | Made | structure: build 139's text and code kept (packet.rs:484; language semantics/types.rs:88; ledger L81); RenderReason preserves the provider code |
| 23 | preparation shared across workers | Prepare each rule in the load dictionary. Prepare the merged graph once per compatible load and target on the owner. After binding, seed each worker dictionary from the frozen call-level dictionary. Share shapes, matcher-free selects and their kernel recipes, static file tests and compiled literal patterns. | Accepted | owner D7: "because we had many forks of perf gians we want the best of all" |
| 24 | Where do operators tests obtain adapters? | Tests and probes implement foreign traits locally. Tests cover operator behavior and its implementations directly. No crate imports or exports test code. | Accepted | owner D8: "we should just assume that contract is correct and we're just running that crate" |

Ordered match and as-of open each referenced physical column once per input. Key comparisons, ordering and projected aliases of the same column share its cursor. Composite key comparisons, symbol validation and as-of hashing use those cursors. The as-of hash and its equality comparisons retain the original projection order. [Physical reader and hash tests](../../../../crates/domain/idiomatic-sh-ryo-operators/src/operator_catalog/collections/operators/ordered_match/keys_test.rs)

Ordered DFS binds the root projection, edge partition and traversal columns before sorting. Hashing, collision checks, duplicate-root detection and output use those same cursors. Each visited edge is emitted in the original DFS order. Ordered DFS retains two distinct refusals from build 139. A single edge with the missing order word returns `MissingDfsOrder` (“ordered-dfs: an edge with no order”). Two outgoing edges of the same partition and source with equal present signed orders return `DuplicateDfsOrder`. The operator checks missing orders before comparing positions, including negative orders. [Traversal cases](../../../../crates/domain/idiomatic-sh-ryo-operators/src/operator_catalog/collections/operators/ordered_dfs/item_test.rs)

## 11. Open items and not checked

Variant C measured −0.294% dagster G1. S1 requires a fresh paired fastapi and dagster comparison of the
store-owned batched traversal; fastapi did not clear its noise check.

| Item | Owner | Why it is open |
|---|---|---|
| 8 operators still have no test on either side | builder (tests.tsv new case tables) | to be written by the builder from build 139's kernels (one tests.tsv row names them) |
| whether a per-step enter and leave on `InstrumentsOff` is free inside the kernels | integrator | the landing-gate lines measure it |
| Upgrade 2 | integrator | Keep per-rule split; record residual SharedSteps::append. Cross-catalog sharing has no implementation. |
| Upgrade 4 | integrator | Ten-worker TS/Rust held to reference; cross-file frozen set unverified. Layered words and shared constants outside measured set. |
| Upgrade 6 | integrator | Split remaining index build cost after sections 1 and 2 before changing code. |
| lines naming a `ryo_table` type | domain/table spike | unproven until the table spike (gate-outcome.md section 8.9, S1) records a pass |
| the driver's recursion through `KernelRun` | builder | only the stubs compile it: no build has proved that `KernelRun` lends `&mut FileBuffers<S>` to a pull and gets it back while a kernel holds a reader of another table (the table listing makes a reader borrow only its table) |
| rows in at `operators.kernel.<word>` | builder | if counting rows in does not compile away under `InstrumentsOff`, it moves to `operators.run` |
| `RunCounts` | builder | it is a run counter kept as build 139 keeps `total_runs`, not profiling code |
| M39: whether every `Need` and `Domain` of build 139's summary maps onto `StepSummary` | application/screen | the screen sheet's open claim (screen/sheet.md section 11) |
| main's comparison cases against build 139 (decision 14) | compare | Original names and inputs map to the actual Rust tests in [tests.tsv](tests.tsv). Build 139 converts mixed number/text operands, rounds numeric comparisons through f64, accepts i128 for integer successors and renders an absent span as empty text in the affix arms. The caller's typed binding and the signed missing-symbol behavior have separate witnesses in [qa.md](qa.md). |

## QA checklist

- [ ] Which caller needs each public operation? [Domain ownership](../../../../../../.agents/skills/ryo-domain-ownership/SKILL.md)
- [ ] Does the service get its dependencies when it’s built? [Dependency injection](../../PATTERN.md#67-injection)
- [ ] Can the caller tell a valid empty result from missing input? [Required inputs](https://github.com/idiomatic-sh/idiomatic/blob/d01f8c7c4d054a54d8605b5a4e1e273a997a52ae/.agents/skills/interface-ownership/SKILL.md)
- [ ] Do the files match the layout in the spec? [Domain roles](../../PATTERN.md#closed-domain-package-inventory) · [Tastemaker rules](../../tm-entries.md#58-domain-and-injection)
- [ ] Can I replay a real fixture with just this package? [Replay contract](../../profiling.md#replaycase-and-the-shared-runner)
- [ ] Did the performance checks meet their budgets? [Performance targets](../../BUILD.md#2-success-criteria)
- [ ] Did this package and its callers pass their checks? [Package checks](../../BUILD.md#22-landing-a-crate-pr) · [Asymptote](https://github.com/idiomatic-sh/idiomatic/blob/f865102d12333b5dae9835bf41ad51942f064624/.agents/skills/asymptote/SKILL.md)
- [ ] What test would catch the last accepted review finding? [Review evidence](qa.md)

[How to record this review](../../REVIEW-CHECKLIST.md#accepted-feedback-review).
