DROPPED (owner: "crate? delete both.")

# inbound/describe: dropped

The owner dropped this crate and the describe capability. It is not built: no spec, brief, listing or work order.
Its number (19) stays unused so no later decision number moves (`checks/decisions.py`).

Build 139's files and tests it would have taken stay behind. The rows below account for them
(`checks/coverage.py` reads the left-behind rows, `checks/tests-coverage.py` the dropped tests).

```tsv
2a207464c	crates/ryo/crates/core/src/inbound/use_cases/{list_relations,describe_relation,list_operators,describe_operator}.rs		-	left-behind	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/core/src/inbound/use_cases/{list_relations,describe_relation,list_operators,describe_operator}/**		-	left-behind	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/core/src/inbound/use_cases.rs	3-4,6-7	-	left-behind	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/core/src/domain.rs	4	-	left-behind	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/core/src/domain/relation_lookup.rs		-	left-behind	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/core/src/domain/relation_lookup/**		-	left-behind	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/core/src/application/metadata.rs		-	left-behind	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/core/src/application/metadata/**		-	left-behind	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/values/src/domain/descriptions/service.rs		-	left-behind	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/values/src/domain/descriptions/service_test.rs		-	left-behind	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/values/src/domain/descriptions/types.rs	6-67	-	left-behind	dropped with the crate: "crate? delete both." (owner)
```

```tsv
2a207464c	crates/ryo/crates/core/src/inbound/use_cases/{list_relations,describe_relation,list_operators,describe_operator}/**	*	-	dropped	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/core/src/domain/relation_lookup/service_test.rs	*	-	dropped	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/core/src/application/metadata/service_test.rs	*	-	dropped	dropped with the crate: "crate? delete both." (owner)
2a207464c	crates/ryo/crates/values/src/domain/descriptions/service_test.rs	a_relation_is_described_with_all_its_columns,the_summary_and_the_description_name_the_relation_alike,a_column_of_a_closed_set_carries_its_words	-	dropped	dropped with the crate: "crate? delete both." (owner)
```
