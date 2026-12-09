# domain/relations: Technical Requirements

## Relations crate directory structure

Target package layout derived from the [move inventory](moves.tsv), [test inventory](tests.tsv) and [build
brief](brief.md). The Django fixture inputs and their digests are recorded in the [capture notes](build-notes.md).

```text
idiomatic-sh-ryo-relations/
├── Cargo.toml
├── LICENSE
├── README.md
├── src/
│   ├── cases.rs
│   ├── catalog.rs
│   ├── catalog/
│   │   ├── collections.rs
│   │   ├── collections/
│   │   │   ├── relations.rs
│   │   │   └── relations/
│   │   │       ├── analyzed_source.rs
│   │   │       ├── analyzed_source/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── annotates.rs
│   │   │       ├── annotates/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── annotation_evaluation.rs
│   │   │       ├── annotation_evaluation/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── assigns.rs
│   │   │       ├── assigns/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── attribute_path.rs
│   │   │       ├── attribute_path/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── binding_event.rs
│   │   │       ├── binding_event/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── binding_read.rs
│   │   │       ├── binding_read/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── binding_resolution.rs
│   │   │       ├── binding_resolution/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── binding_shadow.rs
│   │   │       ├── binding_shadow/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── binding_use.rs
│   │   │       ├── binding_use/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── brace_format_field.rs
│   │   │       ├── brace_format_field/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── brace_format_parse.rs
│   │   │       ├── brace_format_parse/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── bytes_literal.rs
│   │   │       ├── bytes_literal/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── call_argument.rs
│   │   │       ├── call_argument/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── comment.rs
│   │   │       ├── comment/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── compiler_feature.rs
│   │   │       ├── compiler_feature/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── constant_key.rs
│   │   │       ├── constant_key/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── decorates.rs
│   │   │       ├── decorates/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── defines.rs
│   │   │       ├── defines/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── directive.rs
│   │   │       ├── directive/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── document_link.rs
│   │   │       ├── document_link/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── embedded_expression.rs
│   │   │       ├── embedded_expression/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── entry.rs
│   │   │       ├── entry/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── expression_shape.rs
│   │   │       ├── expression_shape/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── expression_type.rs
│   │   │       ├── expression_type/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── file_package.rs
│   │   │       ├── file_package/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── filesystem_executable.rs
│   │   │       ├── filesystem_executable/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── filesystem_file.rs
│   │   │       ├── filesystem_file/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── filesystem_line.rs
│   │   │       ├── filesystem_line/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── filesystem_line_count.rs
│   │   │       ├── filesystem_line_count/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── filesystem_read_failure.rs
│   │   │       ├── filesystem_read_failure/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── flow_block.rs
│   │   │       ├── flow_block/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── flow_edge.rs
│   │   │       ├── flow_edge/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── flow_member.rs
│   │   │       ├── flow_member/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── flow_step.rs
│   │   │       ├── flow_step/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── format_field.rs
│   │   │       ├── format_field/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── format_parse.rs
│   │   │       ├── format_parse/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── format_specification.rs
│   │   │       ├── format_specification/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── function.rs
│   │   │       ├── function/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── function_terminal.rs
│   │   │       ├── function_terminal/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── identifier.rs
│   │   │       ├── identifier/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── impl_block.rs
│   │   │       ├── impl_block/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── implicit_symbol.rs
│   │   │       ├── implicit_symbol/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── inherits.rs
│   │   │       ├── inherits/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── interface.rs
│   │   │       ├── interpolated_string_literal.rs
│   │   │       ├── interpolated_string_literal/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── language_target.rs
│   │   │       ├── language_target/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── literal_expression_parse.rs
│   │   │       ├── literal_expression_parse/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── literal_properties.rs
│   │   │       ├── literal_properties/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── lookup_scope.rs
│   │   │       ├── lookup_scope/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── manifest_diagnostic.rs
│   │   │       ├── manifest_diagnostic/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── mapping.rs
│   │   │       ├── mapping/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── module_identity.rs
│   │   │       ├── module_identity/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── numeric_literal.rs
│   │   │       ├── numeric_literal/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── package_dependency.rs
│   │   │       ├── package_dependency/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── parameter.rs
│   │   │       ├── parameter/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── pattern_child.rs
│   │   │       ├── pattern_child/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── pattern_parse.rs
│   │   │       ├── pattern_parse/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── pattern_syntax.rs
│   │   │       ├── pattern_syntax/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── project_namespace_membership.rs
│   │   │       ├── project_namespace_membership/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── prose.rs
│   │   │       ├── prose/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── qualified_name.rs
│   │   │       ├── qualified_name/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── raw_format_field.rs
│   │   │       ├── raw_format_field/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── raw_format_segment.rs
│   │   │       ├── raw_format_segment/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── reference.rs
│   │   │       ├── reference/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── resolves.rs
│   │   │       ├── resolves/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── scope.rs
│   │   │       ├── scope/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── semantic_child.rs
│   │   │       ├── semantic_child/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── semantic_syntax.rs
│   │   │       ├── semantic_syntax/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── sequence_element.rs
│   │   │       ├── sequence_element/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── source_dependency.rs
│   │   │       ├── source_dependency/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── source_location.rs
│   │   │       ├── source_location/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── standard_library_import.rs
│   │   │       ├── standard_library_import/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── static_call.rs
│   │   │       ├── static_call/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── static_import.rs
│   │   │       ├── static_import/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── string_literal.rs
│   │   │       ├── string_literal/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── syntax_child.rs
│   │   │       ├── syntax_child/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── syntax_error.rs
│   │   │       ├── syntax_error/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── syntax_tree.rs
│   │   │       ├── syntax_tree/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── token_link.rs
│   │   │       ├── token_link/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── type_bound.rs
│   │   │       ├── type_bound/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── visibility.rs
│   │   │       ├── visibility/
│   │   │       │   ├── constants.rs
│   │   │       │   ├── item.rs
│   │   │       │   └── item_test.rs
│   │   │       ├── workspace_member.rs
│   │   │       └── workspace_member/
│   │   │           ├── constants.rs
│   │   │           ├── item.rs
│   │   │           └── item_test.rs
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── schema.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── cells.rs
│   ├── cells/
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── description.rs
│   ├── description/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── form.rs
│   ├── form/
│   │   ├── interface.rs
│   │   ├── service.rs
│   │   └── service_test.rs
│   ├── lib.rs
│   ├── row_writer.rs
│   ├── row_writer/
│   │   ├── constants.rs
│   │   ├── interface.rs
│   │   ├── interface_test.rs
│   │   ├── service.rs
│   │   ├── service_test.rs
│   │   ├── types.rs
│   │   └── types_test.rs
│   ├── terms.rs
│   └── terms/
│       ├── collections.rs
│       ├── collections/
│       │   ├── vocabularies.rs
│       │   └── vocabularies/
│       │       ├── declaration_kind.rs
│       │       ├── declaration_kind/
│       │       │   ├── item.rs
│       │       │   └── item_test.rs
│       │       ├── dependency_kind.rs
│       │       ├── dependency_kind/
│       │       │   ├── item.rs
│       │       │   └── item_test.rs
│       │       ├── dependency_origin.rs
│       │       ├── dependency_origin/
│       │       │   ├── item.rs
│       │       │   └── item_test.rs
│       │       ├── interface.rs
│       │       ├── mapping_kind.rs
│       │       ├── mapping_kind/
│       │       │   ├── item.rs
│       │       │   └── item_test.rs
│       │       ├── parameter_kind.rs
│       │       ├── parameter_kind/
│       │       │   ├── item.rs
│       │       │   └── item_test.rs
│       │       ├── value_kind.rs
│       │       └── value_kind/
│       │           ├── item.rs
│       │           └── item_test.rs
│       ├── constants.rs
│       ├── interface.rs
│       ├── service.rs
│       ├── service_test.rs
│       ├── types.rs
│       └── types_test.rs
├── benches/
│   ├── archive/
│   │   └── sources/
│   │       ├── Cargo.toml.in
│   │       ├── compare-columns.rs.in
│   │       ├── growth_reference.rs.in
│   │       ├── operations.rs.in
│   │       └── reference-catalog.rs.in
│   ├── performance.rs
│   ├── suites.rs
│   └── suites/
│       ├── catalog.rs
│       ├── cells.rs
│       ├── description.rs
│       ├── form.rs
│       ├── row_writer.rs
│       └── terms.rs
└── tests/
    ├── allocations.rs
    ├── compile_fail.rs
    ├── contracts.rs
    ├── fit.rs
    ├── fixtures/
    │   └── catalog/
    │       ├── dagster/
    │       │   ├── case.toml
    │       │   ├── columns.capture
    │       │   ├── declared-terms.capture
    │       │   ├── descriptors.capture
    │       │   ├── nodes.capture
    │       │   ├── requests.capture
    │       │   ├── row-words.capture
    │       │   ├── span-words.capture
    │       │   ├── symbol-meanings.capture
    │       │   └── symbols.capture
    │       ├── django/
    │       │   ├── case.toml
    │       │   ├── columns.capture
    │       │   ├── descriptors.capture
    │       │   ├── nodes.capture
    │       │   ├── requests.capture
    │       │   ├── row-words.capture
    │       │   ├── span-words.capture
    │       │   ├── declared-terms.capture
    │       │   ├── symbol-meanings.capture
    │       │   └── symbols.capture
    │       ├── ruff/
    │       │   ├── case.toml
    │       │   ├── columns.capture
    │       │   ├── declared-terms.capture
    │       │   ├── descriptors.capture
    │       │   ├── nodes.capture
    │       │   ├── requests.capture
    │       │   ├── row-words.capture
    │       │   ├── span-words.capture
    │       │   ├── symbol-meanings.capture
    │       │   └── symbols.capture
    │       └── vscode/
    │           ├── case.toml
    │           ├── columns.capture
    │           ├── declared-terms.capture
    │           ├── descriptors.capture
    │           ├── nodes.capture
    │           ├── requests.capture
    │           ├── row-words.capture
    │           ├── span-words.capture
    │           ├── symbol-meanings.capture
    │           └── symbols.capture
    ├── suites/
    │   ├── allocations.rs
    │   ├── contracts.rs
    │   └── catalog/
    │       ├── allocations.rs
    │       ├── allocations_suite.rs
    │       ├── contract.rs
    │       └── contracts_suite.rs
    └── ui/
        ├── fail_relation_defined_by_a_language.rs
        └── fail_relation_defined_by_a_language.stderr
```

### Source role ownership

| Concept | Data or contract | Operations and their owner |
|---|---|---|
| `catalog` | Folder and NameRef wrap catalog identities. | Resolve names and folders through the catalog. |
| `cells` | FileId, Integer, NodeId, PlaceNumber, TextHash and WorkerNumber carry cell representations. | Interpret cell contents and perform domain operations in the owning service. |
| `description` | LanguageName, RelationName, KindWord, FieldWord, FixedName, HostColumnName and HostRelationName carry spellings. | Construct or validate names where required and resolve relation descriptions. |
| `row_writer` | ReportText and RowKind carry writer inputs. | Write rows and apply row-kind semantics. |
| `terms` | ReasonName, Symbol and UnknownReason represent term identities. | Interpret terms and resolve reason and symbol names. |

The 20 wrappers above share five concept type files. Each named relation in the catalog still has its own
collection entry, module, `item.rs` implementation and listed proof. Catalog lookup stays in the catalog service. The six closed term vocabularies each own their ordered declarations and `Term` implementation in `terms/collections/vocabularies/<name>/item.rs`. The private declaration macro next to the vocabularies’ shared `Term` interface uses each member’s single ordinal declaration to emit its encoder and its reverse spelling lookup. Both use the existing enum spelling. Their public paths remain available through `terms::types` and the crate root. The unknown-reason block carries an open numeric reason and has no closed vocabulary.

The first tree is the package inventory. Use the [domain role rules](../../PATTERN.md#62-domain-roles-and-operation-ownership)
for each role. The destination columns in [moves.tsv](moves.tsv) and [tests.tsv](tests.tsv) locate implementation and proof.


### Package suites and migration

Apply the [domain test suites](../../PATTERN.md#domain-test-suites) at this package’s PR. Use the destinations below
when an older ledger row or command names the previous target. The named predicates and budgets carry forward.

| Inventory item | Target package location | Required evidence |
|---|---|---|
| Public catalog calls on a captured request sequence | `tests/suites/catalog/contract.rs` via `--test contracts` | Compare ordered relation descriptors and columns with the recorded results. |
| Test body in `tests/allocations.rs` | `tests/suites/catalog/allocations.rs` via the thin `tests/allocations.rs` target | `columns_answer_a_static_slice` keeps the same DHAT block count while querying all 82 catalog entries. |
| `tests/compile_fail.rs` and `tests/ui/` | Same trybuild target, input and expected `.stderr` shown above | Keep the sealed relation membership refusal and its diagnostic. |

The Django case records its catalog requests and expected column sequence. Keep package-local service tests,
including the six tree relations. Run `contracts`, `allocations` and `compile_fail` independently and retain
the trybuild diagnostic comparison. The row-writer service constructs a stable row-kind literal for concrete
language writers. Its derived replay sends captured syntax-child rows through a typed writer and checks
all five encoded cells and the independently expected `Missing::Kind` spelling. Each row uses the same
fixed cell encoding as the public `Cells::to_bits` call. Concrete writers are supplied by the caller.

The suite roots register ordinary `#[test]` functions. CI verifies that the expected test names actually pass. Run
the allocation target alone with `-- --test-threads=1` and reset the profiler for each test. TM checks the domain
suite placement and the replay files paired with the production services. Use
`cargo bench -p idiomatic-sh-ryo-relations --bench performance` for the crate-local replay comparison.

## 0. Beads

| Bead | What it tracks | State |
|---|---|---|
| ryo-fmx3.1.13.23.4.171.8 | the spec work for this crate (drafting, review, owner audit) | open |
| ryo-fmx3.1.13.23.5.7 | the crate's build | open |

## 1. Purpose

`domain/relations` (package `idiomatic-sh-ryo-relations`, library `ryo_relations`) owns the relation catalog: what each
relation declares, down to the words and typed cells its rows are written in. It says which relations exist (82), their
columns, what each column holds, and how each relation's rows come about (form, extent, size, keys, scope). It is pure
data and compile-time code and runs nothing. It is its own crate because every layer reads the catalog (the languages,
outbound/language, plan, programs, ryoql, screen, execute, project, lint, validate) and the catalog needs
nothing but the table's cell words and the tree's node words. Four concepts sit behind interfaces (`Catalog`,
`Description`, `Terms`, `Cells`) and one contract (`RowWriter`, the typed row sink a language writes); a crate-private
concept, `form/`, holds the form, key and extent code so each file stays well under the 800-line soft guideline.

## 2. Scope

| In | Out |
|---|---|
| the 82 relations, each a sealed `RelationsItem` with its row struct, column enum and declaration macro | `indent-region` (python) and `mention` (rust): each is filled by one language while every other language answers a `Not*` absence, never `NotYetRead` (checks/leaks.py:150-158); that language declares it as a named relation through `WalkUseCase::named_declarations()` and the engine reads it on the named-relation path (owner, decision D2: "2. no fix it right now"; decision 8) |
| lookups by relation, column and name (`Catalog`), all total | cell layout words (`CellKind`, `CellWord`, `ByteSpan`, `Position`, `Offset`, `Count`, `NameText`, `Half`): domain/table |
| form, extent, size, keys, scope, notes, tree reading of each relation | tree words (`NodeColumn`, `ChildOrdinal`, `KindBits`, `FieldCode`, `PropertyId`, `Extent`, `Flags`, `TOKEN`, `NO_FIELD`, `IMPLIED`, `KIND_LIMIT`): domain/tree |
| what is said of a relation (`Description`): class, folder, provenance, promise, notes, vocabulary | `kinds!`, `Bytes`, `NameNote`: outbound/language |
| the shared names (`RelationName`, `LanguageName`, `KindWord`, `KindVocabulary`, `KindVocabularies`, `FieldWord`, `FixedName`, `HostedRelation`, `HostedColumn`, `HostKind`, `HostRelationName`, `HostColumnName`) | storing rows (the store; `Words` is the store's private packed form) |
| what a `Symbol` cell stands for (`Terms`) and the closed word sets | the run's name dictionary (`TextId`, domain/symbols) |
| the typed cells and node ids (`Cells`, `Value`, `NodeId`, `FileId`, the cross-file `Name`) | a request's identity (the kept cache's `KeyWriter`) |
| the `RowWriter` contract | writing rows: outbound/language implements `RowWriter` |
| `Description::summary`, `Holds` and each item's `summary()` are not built | their one reader, the describe crate, is dropped |

## 3. Definitions

| Term | Meaning |
|---|---|
| relation | a named table the engine and rules read (`Relation`, one variant per catalog item). |
| item | the sealed `RelationsItem` implementation that declares one relation: its class, scope, notes, form, keys, node columns, columns and kinds. |
| form | `FactForm`: a relation is a `NodeTable(NodeExtent)`, read in place from the tree, or `Filled { key, size }`, accessed as rows; provenance distinguishes engine (filesystem-file), manifest and tree producers. |
| extent | `NodeExtent`: a node table covers the file's own tree (`Own`) or its embedded segments too (`Embedded`). |
| size | `RelationSize`: rows per element, per file or per pair. |
| key | `is_key` answers `ColumnKeyness::Key` when no two rows share the column; `KEYS` is the different fact "promised a fill by key". |
| tree reading | `TreeReading`: what the engine reads from the when eligible for a relation (`Nodes`, `Edges`, `Places`, `TokenLinks`) or `Filled`. |
| `Symbol` | one file's name number in a cell; below the closed words it is a name the file wrote. |
| term | a word of a closed set (declaration kinds, parameter kinds, value kinds, mapping kinds, dependency kinds and origins, absence reasons). |
| unit service | a field-less `Clone + Copy + Default` struct implementing one concept's trait (`CatalogService`, `DescriptionService`, `TermsService`, `CellsService`). |
| seal | Only the catalog can implement the foreign conversion from a zero-length item array to CatalogMembership. |
| build 139 | the perf branch tip, commit 2a207464c, the reference the gate compares against; main is f4ae3bd802. |
| G1, G3 | gate rows (gate-nocopy.md): instructions per crate and total +0.2% or less; allocator calls +0.5% or less. |

## 4. Context

| Imports (Ryo crates) | Outside crates | Called by | Crossed per |
|---|---|---|---|
| table, tree | strum =0.27.2 (`derive`); dev: trybuild =1.0.120, dhat =0.3.3 (the allocation test), divan =0.1.21 | every language, outbound/language, plan (`Catalog::tree_reading` when it builds `TreeInput`), programs, ryoql, screen, execute, project, lint, validate, the command line (`Cells::location`), the SDK (re-exports) | element: per relation or column at load and binding, per cell for `symbol_meaning`, `is_term`, `to_bits`, per row for `Rows::write` |

## 5. Contract

### 5.1 Use cases (what the crate offers)

```rust
// ryo_relations::catalog::interface
/// What a query and a plan read of each relation: names, columns, kinds, form, scope and keys. Every call is total
/// and answers from compile-time data on the unit service `CatalogService`; read once per relation per load or binding.
pub trait Catalog {
    /// Every relation of the catalog, in declaration order (82).
    fn all(&self) -> &'static [Relation];
    /// The relation's name as rule text writes it.
    fn name(&self, r: Relation) -> NameRef<'static>;
    /// The relation `text` names, or `NotARelation` when no relation has that name.
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup;
    /// The relation a column belongs to.
    fn relation_of(&self, c: Column) -> Relation;
    /// The relation's number, its index in `all()`.
    fn number_of(&self, r: Relation) -> ryo_table::Count;
    /// The relation's columns in row order; a static slice, so no allocation per call.
    fn columns(&self, r: Relation) -> &'static [Column];
    /// The column's name as rule text writes it.
    fn column_name(&self, c: Column) -> NameRef<'static>;
    /// The column of `r` that `text` names, or `NotAColumn`.
    fn column_named(&self, r: Relation, text: NameRef<'_>) -> ColumnLookup;
    /// The cell kind a column holds.
    fn kind(&self, c: Column) -> ryo_table::CellKind;
    /// The cell kinds of the relation's columns, in row order.
    fn kinds(&self, r: Relation) -> &'static [ryo_table::CellKind];
    /// How the relation's rows come about: read from the tree with its extent, or filled with its key and size.
    fn fact_form(&self, r: Relation) -> FactForm;
    /// Whether the relation's rows are per file or need the whole project.
    fn scope_of(&self, r: Relation) -> RowScope;
    /// The columns a fill by key is promised on (the item's `KEYS`).
    fn key_columns(&self, r: Relation) -> &'static [Column];
    /// Whether no two rows share the column; derived from the item's form, never from `KEYS`.
    fn is_key(&self, c: Column) -> ColumnKeyness;
    /// The extent a node table covers once the language's macro expansions are counted or not.
    fn effective_extent(&self, e: NodeExtent, x: Expansions) -> NodeExtent;
    /// Whether the relation's rows cover the file's own tree (effective extent `Own`).
    fn covers_own_tree_for(&self, r: Relation, x: Expansions) -> TreeCoverage;
    /// Static native eligibility for the plan. The file binding selects the provider.
    fn tree_reading(&self, r: Relation) -> TreeReading;
    /// The table cell kind a host-declared column of kind `k` is stored as.
    fn host_cell_kind(&self, k: HostKind) -> ryo_table::CellKind;
}
// macro ryo_relations::each_relation! (#[macro_export], defined in catalog/schema.rs): expands once per relation
// macro ryo_relations::relation_names! (#[macro_export], #[doc(hidden)], catalog/schema.rs) and one
// ryo_relations::<relation>! per item (#[macro_export], #[doc(hidden)], its item.rs): exported, hidden, because
// `each_relation!` callers and the language's generated code expand them by path (build 139 service.rs:103-105)

// ryo_relations::catalog::constants and cells::constants: the words moved callers name (build 139's values)
/// The `context` argument word of ryoql's front (`"context"`).
pub const CONTEXT: NameRef<'static>;
/// The cell kind word of a number (`"number"`), read by ryoql's front and by `kind_name`.
pub const NUMBER: NameRef<'static>;
/// The `parent` column and direction word (`"parent"`).
pub const PARENT: NameRef<'static>;
/// The `source` column and argument word (`"source"`).
pub const SOURCE: NameRef<'static>;
/// Why a file's syntax relations are partial (`"the file has syntax errors"`), read by execute's coverage.
pub const SYNTAX_ERRORS: NameRef<'static>;
/// Why a file has no rows (`"the file could not be parsed"`), read by execute's coverage.
pub const UNPARSED: NameRef<'static>;
/// The first ordinal `diagnostic_id` gives a diagnostic (0x8000_0000), read by execute's refusal.
pub const DIAGNOSTIC_BASE: ryo_tree::ChildOrdinal;
/// The worker of the steps after the files were read (`WorkerNumber(u32::MAX)`), read by the language's symbol table.
pub const CROSS_FILE: WorkerNumber;
/// The place bit of a name those steps made (1 << 31), read by the language's symbol table as `u32::from(CROSS_PLACE)`.
pub const CROSS_PLACE: PlaceNumber;

// ryo_relations::description::interface
/// What is said of a relation beyond its shape: class, folder, provenance, promise, notes and vocabularies. Read by
/// screen (`class_of`), project (`needs_notes`), the language and programs (the promise), per request or at link.
pub trait Description {
    /// The relation's class (code, document, manifest, ..), which screen groups by.
    fn class_of(&self, r: Relation) -> Class;
    /// The folder the relation's item lives in.
    fn folder_of(&self, r: Relation) -> Folder;
    /// Where the relation's rows come from: the engine, manifests or trees.
    fn provenance_of(&self, r: Relation) -> Provenance;
    /// Whether every language must fill the relation (`Baseline`) or only one that claims its capability.
    fn promise_of(&self, r: Relation) -> RelationPromise;
    /// Whether filling the relation needs the reader's notes.
    fn needs_notes(&self, r: Relation) -> RelationNotes;
    /// Whether the column's symbols are open names or words of a closed block.
    fn vocabulary_of(&self, c: Column) -> Vocabulary;
}

// ryo_relations::terms::interface
/// What a `Symbol` cell stands for and how a language writes the closed words. Per cell, so every call is two
/// subtractions and a `match` that inline.
pub trait Terms {
    /// The meaning of one symbol: a name the file wrote, a word with its text, an unknown with its reason, or unassigned.
    fn symbol_meaning(&self, s: Symbol) -> SymbolMeaning;
    /// Whether the symbol is a closed word (`Term`) or a name.
    fn is_term(&self, s: Symbol) -> Wordness;
    /// The symbol a language writes for a closed word.
    fn term_symbol<T: Term>(&self, term: T) -> Symbol;
    /// The symbol a language writes when it cannot resolve a value, carrying why.
    fn unknown_symbol(&self, reason: UnknownReason) -> Symbol;
    /// Every declared word with its symbol and text; walked at load seeding by the caller that holds the instruments.
    fn declared_terms(&self) -> impl Iterator<Item = DeclaredTerm>;
    /// The texts of one word block, in order; Judge traverses this block for each eligible comparison.
    fn words_of(&self, block: WordBlock) -> Vec<ryo_table::NameText<'static>>;
    /// The name of the block's owner, as reports write it.
    fn owner_of(&self, block: WordBlock) -> ryo_table::NameText<'static>;
    /// The name of an absence cause, as reports write it.
    fn reason_name(&self, cause: AbsenceCause) -> ryo_table::NameText<'static>;
}

// ryo_relations::cells::interface
/// A typed cell as a table word and back, and node ids. Per cell, inlined: a shift or a `match` per call.
pub trait Cells {
    /// Encode a typed cell. Value::Name stores only its hash, discarding the place.
    fn to_bits(&self, v: Value) -> ryo_table::CellWord;
    /// Decode by the supplied one of six stored kinds. The word cannot recover a name’s place.
    fn decode(&self, k: ryo_table::CellKind, w: ryo_table::CellWord) -> Value;
    /// The node id of the node at `at` in file `f` (file and position, 32/32).
    fn node_id(&self, f: FileId, at: ryo_table::Position) -> NodeId;
    /// The file half of a node id.
    fn node_file(&self, n: NodeId) -> FileId;
    /// The position half of a node id.
    fn node_position(&self, n: NodeId) -> ryo_table::Position;
    /// The node id a diagnostic of file `f` gets, numbered from `DIAGNOSTIC_BASE` by its ordinal.
    fn diagnostic_id(&self, f: FileId, o: ryo_tree::ChildOrdinal) -> NodeId;
    /// Whether a span points at real text (`Located`) or is `NO_SPAN` (`Absent`).
    fn location(&self, s: ryo_table::ByteSpan) -> Locatedness;
}
```

### 5.2 Ports (what the crate needs or implements)

```rust
// ryo_relations::catalog::collections::relations::interface
/// Evidence that only an admitted catalog item can supply the conversion required by RelationsItem.
pub struct CatalogMembership {
    /// Keeps construction inside the catalog.
    _private: (),
}

/// One relation's declaration, implemented only by this crate's items (sealed); a language is generic over it, never
/// `dyn`, so writing a row is monomorphic.
pub trait RelationsItem: Sized + 'static where CatalogMembership: From<[Self; 0]> {
    /// The relation's row struct, one pub field per column.
    type Row;
    /// The relation's column enum, one unit variant per column.
    type Column: Copy;
    /// A row's cells as table words (`[CellWord; N]` on the stack).
    type Words: AsRef<[ryo_table::table::types::CellWord]>;
    /// The relation's class.
    const CLASS: Class;
    /// Per file or per project.
    const SCOPE: RowScope;
    /// Whether filling needs the reader's notes.
    const NOTES: RelationNotes;
    /// How rows come about; carries the extent or the size.
    const FORM: FactForm;
    /// The columns a fill by key is promised on (not uniqueness).
    const KEYS: &'static [Column];
    /// Which columns map to which tree node column, for node tables.
    const NODE_COLUMNS: &'static [TreeColumn<Self::Column>];
    /// A row's cells as words; called once per row a language writes.
    fn words(row: Self::Row) -> Self::Words;
    /// The relation this item declares.
    fn relation() -> Relation;
    /// The item's columns in row order, a static slice.
    fn columns() -> &'static [Self::Column];
    /// The cell kinds in row order.
    fn kinds() -> &'static [ryo_table::table::types::CellKind];
    /// The cell kind of one column.
    fn kind(column: Self::Column) -> ryo_table::table::types::CellKind;
}
// ryo_relations::catalog::types
/// One entry of `NODE_COLUMNS`: a relation column and the tree node column it is read from.
pub struct TreeColumn<C> {
    /// The relation's column.
    pub column: C,
    /// The tree's node column it reads.
    pub node: ryo_tree::NodeColumn,
}

// ryo_relations::terms::interface
/// The handle of `Terms`: each closed word set implements it, so `term_symbol` takes any of them. Implemented by
/// `DeclarationKind`, `ParameterKind`, `ValueKind`, `MappingKind`, `DependencyKind` and `DependencyOrigin`.
pub trait Term: Copy {
    /// The block of numbers the set's words are in.
    const BLOCK: WordBlock;
    /// The word's number within its set.
    fn number(self) -> ryo_tree::ChildOrdinal;
    /// The word as text, for where it leaves the engine.
    fn text(self) -> ryo_table::NameText<'static>;
}

// ryo_relations::row_writer::interface
/// The typed row sink for one row type; outbound/language's filler writer implements it, so this crate has no
/// service for it.
pub trait Rows<Row> {
    /// Writes one row; called once per row a language fills.
    fn write(&mut self, row: Row);
    /// Reports that the file's rows are partial, with what is missing.
    fn partial(&mut self, report: ReportText<'_>, missing: Missing);
    /// Reports that the rows of file `file` are partial, with what is missing.
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing);
}
/// The contract a language's filler writes to: `Rows<Row>` for every row type of the catalog, one bound for all.
pub trait RowWriter: /* Rows<Row> for every row type of the catalog */ {}
/// What a partial report says is missing.
pub enum Missing {
    /// Any row of the relation may be missing.
    Any,
    /// Rows of this kind may be missing.
    Kind(RowKind),
}
/// A kind of row, as a partial report names it.
pub struct RowKind(&'static str);
```

### 5.3 Factories (how an edge builds it)

```rust
/// Answers `Catalog`; field-less, Clone + Copy + Default, built by `Default` at the edge.
pub struct CatalogService;
/// Answers `Description`; field-less, Clone + Copy + Default.
pub struct DescriptionService;
/// Answers `Terms`; field-less, Clone + Copy + Default.
pub struct TermsService;
/// Answers `Cells`; field-less, Clone + Copy + Default.
pub struct CellsService;
```

`CatalogService` answers `fact_form`, `scope_of`, `key_columns`, `is_key`, `effective_extent`, `covers_own_tree_for` and
`tree_reading` through its own crate-private `Form` implementation in `form/service.rs` (static dispatch). The `const fn` forms of
`number_of`, `capability_relation`, `provenance_of`, `owner_of` and `unknown_symbol` stay private in service.rs (a trait
method cannot be `const`; no caller builds a constant from them). This crate implements `RowWriter` (the blanket impl
over every writer of all the catalog's rows, listed under PORTS), `Term` (the six closed sets, listed) and
`RelationsItem` (each item).
File fills write through a generic sink. The erased project entry dispatches once per project row. Hot loops use
generic sinks. Plan calls `tree_reading` at logical construction and retains the relation address for table fallback.
Nodes, Edges, Places and TokenLinks have distinct native schemas. At file binding a reader table wins for every form.
Places retains file, span and endpoint coordinates. TokenLinks retains source, target, link kind, file and source span.
TokenLinks also requires available token order. Operators consumes the plan and file guards.

The hidden exports are `relation_names!` and the 82 item macros. Callers of `each_relation!` and the language's
generated code expand them by path;
`kept_relations!`, `optional_relations!` and `relation_row!` stay private. Constants keep build
139's values: `DIAGNOSTIC_BASE: ryo_tree::ChildOrdinal` is 0x8000_0000 (public) and `CROSS_PLACE:
PlaceNumber` is 1 << 31 (the place bit of a derived cross-file symbol; public with `CROSS_FILE`, ledger L74);
`ChildOrdinal` is what the tree's `ordinal_of` answers. `NO_SPAN` is the table's, re-exported here (`pub use
ryo_table::NO_SPAN`).
Callers reach the services as methods: outbound/language re-exports `Catalog`, `CatalogService`, `Cells`,
`CellsService`, `Terms`, `TermsService`; the command line calls `Cells::location`; plan calls `Catalog::scope_of`; the
SDK's `ryo::languages` re-exports follow.

The domain functions kind_column, kind_name, capability_relation and is_declaring belong to their services.
Only crate code can name them or their private result enums.

The private unit test exercises the blanket RowWriter implementation using local sinks for all admitted row types.
Write SyntaxChild parent/child pairs (10, 11) and (20, 21), each with ordinal 0, field 0 and file 1.
Between writes, report Any with reason "first", then Kind("token") with reason "second" for the current file.
Report Any on file 2 with reason "third" and Kind("token") on file 3 with reason "fourth".
The test compares the local writer's row order and all four reports with the expected sequence.
Check relation SyntaxChild, file, reason, missing kind and exact multiplicity. Inspect cells in place.

### 5.4 Key types

```rust
// catalog/types.rs
/// One relation of the catalog (82 variants, one per item). Derives Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord,
/// Hash as build 139: a fill call takes one out of `WalkEngine::projections()` and callers key sets by it.
pub enum Relation { /* one variant per item */ }
/// One column of one relation: `<Relation>(<Relation>Column)` per relation; the same derives as `Relation`.
pub enum Column { /* one variant per relation */ }
/// How a relation's rows come about.
pub enum FactForm {
    /// Read in place from the tree, never filled; covers this extent.
    NodeTable(NodeExtent),
    /// Rows accessed through a table. Catalog provenance identifies their producer.
    Filled {
        /// Which column identifies a row.
        key: FilledKey,
        /// How many rows per element, file or pair.
        size: RelationSize,
    },
}
/// Which column identifies a filled relation's row.
pub enum FilledKey {
    /// One row per value of this column.
    Unique(Column),
    /// Many rows per value of this column.
    Many(Column),
    /// The whole row is the key.
    Whole,
}
/// What a node table covers.
pub enum NodeExtent {
    /// The file's own tree.
    Own,
    /// The embedded segments too.
    Embedded,
}
/// How many rows a filled relation has.
pub enum RelationSize {
    /// Rows for each element.
    PerElement,
    /// One row for a file.
    PerFile,
    /// A row for a pair.
    PerPair,
}
/// Whether a relation's rows need the project.
pub enum RowScope {
    /// Rows come from one file.
    File,
    /// Rows need the whole project.
    Project,
}
/// Whether filling needs the reader's notes.
pub enum RelationNotes {
    /// Notes are needed.
    Needed,
    /// Notes are not needed.
    Unneeded,
}
/// Whether no two rows share a column.
pub enum ColumnKeyness {
    /// No two rows share it.
    Key,
    /// Rows may share it.
    Plain,
}
/// What the engine reads from the tree for a relation.
pub enum TreeReading {
    /// The tree's nodes with their kinds (`syntax_tree`, `semantic_syntax`).
    Nodes,
    /// The tree's parent-child edges (`syntax_child`, `semantic_child`).
    Edges,
    /// Each element's place in the file (`source_location`).
    Places,
    /// Each token's link to its source token (`token_link`).
    TokenLinks,
    /// Table access. Engine, manifest and tree provenance distinguish the producers.
    Filled,
}
/// Whether the language's tree holds macro expansions (build 139's `includes_expansions: bool`).
pub enum Expansions {
    /// Expansions are in the tree, so an embedded extent counts.
    Included,
    /// No expansions.
    Excluded,
}
/// Whether a relation's rows cover the file's own tree.
pub enum TreeCoverage {
    /// They do (effective extent `Own`).
    OwnTree,
    /// They do not.
    NotOwnTree,
}
/// What `relation_named` answers.
pub enum RelationLookup {
    /// The named relation.
    Found(Relation),
    /// No relation has the name.
    NotARelation,
}
/// What `column_named` answers.
pub enum ColumnLookup {
    /// The named column.
    Found(Column),
    /// The relation has no column of that name.
    NotAColumn,
}
/// What `kind_column` answers.
pub(crate) enum KindColumn {
    /// The column saying what kind of thing a row is.
    Kinded(Column),
    /// The relation has no such column.
    Unkinded,
}
/// What `promise_of` answers.
pub enum RelationPromise {
    /// Every language fills it.
    Baseline,
    /// Only a language claiming this capability fills it.
    Optional(OptionalCapability),
}
/// One optional capability (45 variants, one per relation declared optional; new capabilities append at the end to preserve existing variant order).
pub enum OptionalCapability { /* one variant per optional relation */ }
/// A relation's class (`Code`, `Document`, `Engine`, `Keyed`, `Lexical`, `Literal`, `Manifest`, `Structure`).
pub enum Class { /* the eight classes */ }
/// Where rows come from (`Engine`, `Manifests`, `Trees`).
pub enum Provenance { /* the three sources */ }
/// Whether rows declare something (`Declares`, `Silent`).
pub(crate) enum RelationDeclaring { /* the two answers */ }
/// The folder an item lives in.
pub struct Folder(&'static str);
/// A borrowed name as rule text writes it.
pub struct NameRef<'a>(&'a str);

// The seven owned names retain private boxed spellings, reciprocal String conversions and AsRef<str>.
// description/types.rs: the names a relation and its kinds are known by beyond the catalog
/// The name of a relation Ryo owns or a host declares; one definition for values', the SDK's and plan's.
pub struct RelationName(Box<str>);
/// A language's name; here so plan (domain) can name it.
pub struct LanguageName(Box<str>);
/// One node kind a language declares.
pub struct KindWord(Box<str>);
/// One language's words, the item of `KindVocabularies`.
pub struct KindVocabulary {
    /// The language.
    pub language: LanguageName,
    /// Its node kinds.
    pub kinds: Vec<KindWord>,
    /// Its field words.
    pub fields: Vec<FieldWord>,
    /// Its fixed names.
    pub fixed: Vec<FixedName>,
}
/// Every linked language's words, which validate checks a query's kinds against.
pub struct KindVocabularies(pub Vec<KindVocabulary>);
/// A relation a host declares for one request. Derives Clone, Debug, PartialEq, Eq as build 139: the edges' refusal
/// adapter lends them to validate (`ValidateRequest.hosted: Vec<HostedRelation>`), whose request compares and prints.
pub struct HostedRelation {
    /// Its name.
    pub name: HostRelationName,
    /// Its columns.
    pub columns: Vec<HostedColumn>,
}
/// One column of a hosted relation. Derives Clone, Debug, PartialEq, Eq.
pub struct HostedColumn {
    /// Its name.
    pub name: HostColumnName,
    /// Its kind; `host_cell_kind` gives the table kind.
    pub kind: HostKind,
}
/// The kinds a host may declare.
pub enum HostKind {
    /// A file.
    File,
    /// A number.
    Number,
    /// A text.
    Text,
}

// terms/types.rs
/// One file's name number in a cell; below the closed words it is a name the file wrote.
pub struct Symbol(u32);
/// The symbol of no name; a constant, not a declaration of its own.
pub const NO_SYMBOL: Symbol;
/// What `symbol_meaning` answers.
pub enum SymbolMeaning {
    /// A name a file wrote (below the words).
    Name,
    /// A word of a closed set, with its text.
    Word(ryo_table::NameText<'static>),
    /// The value a language writes when it cannot resolve one, with why.
    Unknown(UnknownReason),
    /// In the words' range but no declared word.
    Unassigned,
}
/// Why a value could not be resolved.
pub struct UnknownReason(u8);
/// One item of `declared_terms`.
pub struct DeclaredTerm {
    /// The word's symbol.
    pub symbol: Symbol,
    /// The word's text.
    pub text: ryo_table::NameText<'static>,
}
/// A block of closed words (`Declaration`, `Parameter`, `Value`, `Mapping`, `Dependency`, `Unknown`, `Origin`).
pub enum WordBlock { /* the seven blocks */ }

// cells/types.rs: the typed cells
/// One typed cell of a row, sixteen bytes.
pub enum Value {
    /// A tree node.
    Node(NodeId),
    /// One file's name number.
    Symbol(Symbol),
    /// A name that left its file.
    Name(Name),
    /// A file.
    File(FileId),
    /// A byte span.
    Span(ryo_table::ByteSpan),
    /// A number.
    Number(Integer),
    /// A flag.
    Flag(Flag),
}
/// A file's number in the run.
pub struct FileId(u32);
/// A node: its file and position, 32/32.
pub struct NodeId(u64);
/// A number cell.
pub struct Integer(i64);
/// A flag cell.
pub enum Flag {
    /// Off.
    Lowered,
    /// On.
    Raised,
}
/// A name that left its file: its text's hash and where its text is. Equal, ordered and hashed by `hash` alone
/// (hand-written impls, build 139 types.rs:126-156), so a cross-file join matches one text wherever its place is.
pub struct Name {
    /// The hash of its text.
    pub hash: TextHash,
    /// A clear high bit indexes logged places. CROSS_PLACE marks the symbol of a derived cross-file name.
    pub place: PlaceNumber,
}
/// Where a cross-file name's text is.
pub struct NamePlace {
    /// Read from source or derived by a worker.
    pub origin: Origin,
    /// The file.
    pub file: FileId,
    /// Start offset.
    pub start: ryo_table::Offset,
    /// End offset.
    pub end: ryo_table::Offset,
}
/// Where a name came from.
pub enum Origin {
    /// Written in source.
    Source,
    /// Derived by this worker.
    Derived(WorkerNumber),
}
```

Every `ryo_relations::Name` path a caller writes keeps working: `src/lib.rs` re-exports each listed item flat and each
item module as `<module>` (`ryo_relations::syntax_error::SyntaxErrorRow`).

Each concept declares its opaque payloads and transparent conversions in types.rs. Its service owns checked construction and nontrivial access. Integer constants use from_le_bytes and borrowed
text constants use literal. Runtime callers use From in each direction.
Only NameRef, ReasonName, UnknownReason, FileId, Integer, Symbol and RowKind expose const construction.
PlaceNumber, WorkerNumber and ReportText have crate-private const constructors for the local constants.
Opaque integer and text values use reciprocal From conversions. Const integer constructors preserve all bits.
Text literal constructors validate UTF-8 during const evaluation. Private const helpers work on raw representations
inside the defining module. Table and tree values use their listed conversions. The six term sets keep their
declaration order, EnumCount, static text conversions and IntoEnumIterator. Their private tag decoders return a miss
past the last variant. Term::number and Term::text preserve the declared ordinal and spelling.

## 6. Requirements

| ID | Requirement | Verified by |
|---|---|---|
| REQ-RELATIONS-1 | Every lookup MUST be total: it answers for every relation, column or symbol, and a case with nothing to give MUST be a named variant, never an `Option`. | tests `a_name_no_relation_has_finds_nothing`, `a_number_past_the_last_word_is_no_word`, `symbol_meaning_names_every_corner`; listing check |
| REQ-RELATIONS-2 | Name resolution MUST scan borrowed names in declaration order (up to 82) or the selected relation’s columns in row order, returning NotARelation or NotAColumn on exhaustion. Both scans and static column reads allocate nothing. The two word-list calls may allocate. | Lookup hit and miss cases, static-slice test, G1 and G3 |
| REQ-RELATIONS-3 | Only the catalog MUST admit an item through its membership conversion. | trybuild rejects the otherwise complete external item solely on the missing From bound |
| REQ-RELATIONS-4 | One definition per fact: `is_key` MUST be derived from each item's form, never restated by hand and never read from `KEYS`; the extent and size MUST live inside the form, once. | tests `is_key_equals_the_twelve_columns_it_replaces`, `every_form_names_its_one_extra_fact`, `a_cross_file_name_is_equal_ordered_and_hashed_by_its_hash` |
| REQ-RELATIONS-5 | Optional relations and optional capabilities MUST be one set, proved by a round trip both ways. | test `optional capability identities round trip without weakening baseline` |

The catalog MUST retain the general relations used by the upgrade §7 query. Benchmarks owns its query move.
Keep whole fills. M49 defers demand narrowing. No relation move or listing change is due for the query. The section
8 cells check answers and cost.

## 7. Behaviour

```gherkin
Feature: total lookups

  Scenario: a relation found by its name
    Given the catalog
    When relation_named is called with the name of each relation in all()
    Then each answer is RelationLookup::Found with that relation

  Scenario: a name no relation has
    Given the catalog
    When relation_named is called with a name no item declares
    Then the answer is RelationLookup::NotARelation

  Scenario: every corner of a Symbol
    Given a Symbol below the closed words, a declared word, an unknown reason's symbol and an unassigned number in the words' range
    When symbol_meaning is called on each
    Then the answers are Name, Word with its text, Unknown with its reason, and Unassigned

Feature: keys come from the form

  Scenario: the derived keys equal build 139's list
    Given every item's FORM and NODE_COLUMNS
    When is_key is asked for every column
    Then exactly 14 key columns answer Key: build 139's 12 retained plus `document-link.id` and `impl-block.id`

  Scenario: a column only in KEYS is plain
    Given scope's Child column and token_link's Source column, each in KEYS and neither unique
    When is_key is asked for them
    Then both answer Plain

  Scenario: each form carries its one extra fact
    Given the catalog
    When fact_form is asked for every relation
    Then the 4 node tables each carry an extent and the filled relations each carry a size

Feature: tree reading

  Scenario: six relations are eligible for native reads
    Given the catalog
    When tree_reading is asked for every relation
    Then syntax_tree and semantic_syntax answer Nodes, syntax_child and semantic_child answer Edges, source_location answers Places, token_link answers TokenLinks
    And every other relation answers Filled

Feature: the seal

  Scenario: a language defines a relation
    Given a crate outside ryo_relations that implements RelationsItem for its own type
    When it compiles
    Then the only error is the missing From<[Local; 0]> conversion for CatalogMembership

Feature: optional capabilities

  Scenario: the round trip
    Given every OptionalCapability
    When capability_relation is applied and then promise_of
    Then each answer is Optional with the same capability, and no Baseline relation is reached
    And 45 distinct optional pairs round-trip and a separate baseline sentinel gives a total of 46

Feature: no allocation per lookup

  Scenario: columns answers a static slice
    Given dhat::Alloc as the global allocator in a process of its own
    When columns is called for every relation
    Then the allocation count does not change

Feature: a name that left its file

  Scenario: two places of one text
    Given two Names with the same hash and different places
    When they are compared, ordered and hashed
    Then they are equal, compare Equal and hash alike
    And encoding each Value::Name yields the identical hash word
    And decoding uses the supplied stored kind and cannot recover the place
    And names with different hashes compare unequal

Feature: the RowWriter contract

  Scenario: a writer receives the declared row
    Given a private test writer expecting the declared cells
    When a relation's row is written through Rows::write
    Then its local TableWrite mock compares each borrowed cell in order and accepts exactly one row
    And partial reports for Missing::Any and Missing::Kind in this file survive further writes
    And partial_at for two project files preserves each relation, file, kind and reason exactly once
    And the expected reports equal the local sink's retained reports, including their count
```

### 7.1 Optional relation contracts (`filesystem.line`, `document-link`, `impl-block`, `type-bound`)

- **`filesystem.line`** (`Provenance::Engine`, `OptionalCapability::FilesystemLine`, `keys [File, Line]`): optional engine-supplied relation filled on demand in `engine` (PR `#111`) only when a query explicitly reads `"filesystem.line"`, avoiding eager per-line interning of every file in a repository.
- **`document-link`**, **`impl-block`**, **`type-bound`** (`Provenance::Trees`, optional syntax capabilities): declared in the catalog ready for upcoming Rust and Markdown provider crates after PR `#112`.
- **`impl-block.kind`**: closed vocabulary column (`"inherent"` vs `"trait"`), with no empty-string sentinel; for `"trait"` impl blocks, `inherits` already provides the implemented trait path.
- **`type-bound.param` encoding**:
  - Simple parameter bounds (`fn f<T: Trait>()`): `param` is the written parameter name (`"T"`), `bound` is the written trait path (`"Trait"`).
  - Complex `where` predicates (`where Vec<T>: Trait`): `param` carries the written bounded type text (`"Vec<T>"`), and `bound` carries the written trait path (`"Trait"`).
  - `impl Trait` bounds (argument or return position): `param` carries `"impl"` (the anonymous `impl Trait` position), and `bound` carries each written trait path (`"Trait"`).
  - Higher-ranked trait bounds (`for<'a> Fn(&'a T)`): the `for<'a>` binder is preserved on the written `bound` (or on `param` when attached to a `where` predicate's bounded type, e.g. `for<'a> &'a T`).
  - Lifetime outlives bounds (`'a: 'b` or `T: 'static`): `param` is the bounded lifetime or type (`"'a"` or `"T"`), and `bound` is the outlived lifetime (`"'b"` or `"'static"`).

## 8. Performance

No perf gain's code lives here; the catalog holds the declarations these perf-gains.tsv rows depend on.

| Gain it carries | Where it lives | What in the contract it depends on |
|---|---|---|
| row 3, upgrades.md §7 | benchmarks rewrites the query over the general catalog | 587 byte-equal findings, cases and Ruff parity |
| row 4: project relations only where needed | `RowScope::Project` | `scope_of` |
| row 7: the plan's cut by partition | `SCOPE` | `scope_of` |
| row 12: node tables never filled, filled relations at first read | `FactForm` | `fact_form` |
| row 24: one provider call per file | `FactForm`, `NodeExtent` | `fact_form` |
| row 31: a language publishes a fact as a relation | the `binding_resolution`, `lookup_scope` items | `RelationsItem` |
| row 39: tree relations read in place as columns | `FactForm::NodeTable`, `NodeColumn` | `fact_form`, `NODE_COLUMNS` |
| row 44: facts written as columns of a catalog relation | `FactForm::Filled` with `FilledKey` | `fact_form`, `key_columns` |
| row 56: rule text over `token_link`, `annotation_evaluation` | those two items, declared once | their items, `columns`, `FactForm::Filled` |
| no allocation per project row | `catalog/service.rs` | `columns` answers `&'static [Column]` (build 139 allocates twice per call) |

| Mechanism it must not change | Why |
|---|---|
| M8 | The owner binds selected Relation inputs once per compatible load and language before spread. Workers read BoundPrograms. D1 retains worker-local first-ask records. |

| Gate cell it answers for | Build 139 | Pass rule |
|---|---|---|
| G1 instructions in `ryo_relations` on fastapi, dagster, hono, ripgrep, root | measured beside the new tree | +0.2% or less when the crate is at least 1% of build 139's total; below that floor it is judged inside the total |
| G1 program total, same five workloads | measured beside the new tree | +0.2% or less |
| G3 allocator calls, same five workloads | measured beside the new tree | +0.5% or less |
| Upgrade §7, one-worker Python CPU on fastapi and dagster | I001 fastapi 1,354 M finishing Ir, 0.455 s | 413 M Ir, 0.22 s and CPU improvement beyond noise |
| peak heap at one and ten workers on the eight benches | brief.md section 2 (from gate-outcome.md) | `median(new) <= median(build 139) x (1 + NF)` |
| findings on the 12 workloads | build 139's findings | identical |
| Ruff suppression on dagster (`fragments/noqa-ranges.ryoql` reads `indent-region` on the named path; perf row 56) and the Tastemaker rules that read `mention` (decision 8) | gate-outcome.md section 8.4 | answers identical; no worse than build 139 beyond NF |

## 9. Dependency injection and measurement

| Constructor | Takes (each collaborator and its trait) | Composed by |
|---|---|---|
| `CatalogService::default()` | nothing (field-less unit) | the edges; callers hold `R: Catalog` |
| `DescriptionService::default()` | nothing | the edges; callers hold `D: Description` (screen's `class_of`, project's `needs_notes`) |
| `TermsService::default()` | nothing | the edges; callers hold `T: Terms` (execute, screen, the languages) |
| `CellsService::default()` | nothing | the edges; callers hold `C: Cells` (the languages, outbound/language, execute) |

The edge hands each using service its Catalog, Description, Cells or Terms dependency through new.
The production implementation may be zero-sized. Name scans allocate nothing. They stop at the first match or
inspect all 82 relations or every column in the selected relation, returning NotARelation or NotAColumn on a miss.

| Never builds or reaches for itself | Handed in instead |
|---|---|
| a store, a scheduler, a clock, another crate's service, a global or `static` mutable, a singleton, an allocation on a row path | rows go out only through the `RowWriter` a caller lends |

| No flags: build 139 behaviour switch | Replaced by |
|---|---|
| `includes_expansions: bool` argument | `Expansions { Included, Excluded }` |
| `covers_own_tree_for(..) -> bool` | `TreeCoverage { OwnTree, NotOwnTree }` |

| Measuring point | Where | Rows in / out |
|---|---|---|
| none | callers measure ordered name scans and word-list traversal. Per-cell operations inline. | no |

Places with deliberately no point: every `Catalog`, `Description`, `Terms` and `Cells` method (per element or per cell),
`RowWriter` and `Rows<Row>` (per row), `RelationsItem` and `Term` (per element). Programs walks the vocabulary when
seeding a load. Judge calls Terms::words_of for each eligible comparison,
including repeated blocks. On an unknown word it retains the owner, ordered choices and filter span. Each caller
measures its own traversal. `ryo_relations` is measured out of process by crate (Callgrind `CRATE ryo_relations`)
and by its bench.

ProjectPopulationEnv receives the edge-selected Catalog and Description through new. Population asks needs_notes.
Reject a supplied named schema colliding with the catalog before use.

## 10. Decisions

| # | Decision | Outcome | State | Why |
|---|---|---|---|---|
| 1 | Cell layout words (`CellKind`, `CellWord`, `ByteSpan`, `Position`, ..) and `NameText` are defined in three places: where do they live? | The 12 move down to `table` (`KindBits`, `FieldCode`, `PropertyId` to `tree`); `Symbol`, `NO_SYMBOL`, `TextHash`, `Rows` and `RowWriter` stay here | Accepted | one definition each, and this crate imports `table`, below it |
| 2 | How rows come about (form, extent, size, keys) is catalog knowledge a plan needs when rules load: where does it live, and what is a key? | All of it stays here; `is_key` is derived from the form, never from `KEYS` (that would mark 11 shared columns unique); the typed cells and the cross-file name stay here | Accepted | the plan reads them at load without importing an outbound crate; one definition for each of the two key concepts |
| 3 | One sealed trait plus `all()`, or a second way in for each caller? | The three ways callers use today (the sealed item, the by-value lookups, the generated macros) are the contract; The owner binds selected Relation inputs once per compatible load and language before spread. Workers read BoundPrograms. | Accepted | RyoQL uses Catalog directly for the by-value access pattern |
| 4 | `capability_relation` and `is_declaring` were deleted at the tip because nothing called them: restore? | Keep both as private helpers with the round-trip test | Accepted | the check that capabilities and optional relations are one set; no orphan public type |
| 5 | Sixteen tree words and macros sat in this crate with no home: where do they go? | The tree words to `domain/tree`; `Half` to the table; `kinds!`, `Bytes`, `NameNote` to outbound/language; `Words` is the store's private form | Made | a catalog that owns one thing; owner: "make it now" |
| 6 | A test of a catalog refusal that cannot happen with a static catalog (the catalog adapter's `fails`)? | The compiler proves it: the row stays restated as out of reach by type | Accepted | the static `Catalog` cannot fail |
| 7 | `Description` lost its only caller with describe: keep it? | Keep it; it has callers again (screen's `class_of`, project's `needs_notes`) | Accepted | a designed contract is not removed on dead-code evidence |
| 8 | `indent-region` and `mention` (each filled by one language; every other answers a `Not*` absence): keep them in the catalog? | They leave the catalog in this build: python declares `indent-region` and rust `mention` as named relations, read on build 139's named path (`supplier.named(schemas, ..)`, partials kept apart); 78 relations, 12 key columns, 74 filled; mechanisms.md row for the move; gate-outcome.md cells for Ruff suppression and the `mention` rules | Accepted | owner (D2): "2. no fix it right now"; the leak rule (languages/sheet.md 5L): "we also need to prove that language concepts and benchmark rules have no leaked into any of the ryo crates" |
| 9 | `columns(relation)` and `RelationsItem::columns()` built a `Vec` per call at build 139: keep the static slice? | Kept: `&'static [Column]`, the same columns in the same order | Settled | R4 and U2 select static storage. Repeated lookup allocates zero item or erased catalog vectors. |
| 10 | How does the catalog admit an item? | Each admitted item supplies From<[Item; 0]> for the opaque CatalogMembership. Generic callers repeat the bound. | Made | structure, coherence prevents downstream membership |
| 11 | Build 139 numbers a relation and a closed word with `as` under `#[expect]` and `#![allow]`: how without them? | `number_of`: one generated `match` of positions; `Term::number`: one `match` that `term!` generates from the set's variants; `unknown_symbol`: `u32::from_le_bytes([raw_reason, 0, 0, 0])` (still `const`); `declared_terms`: `(first..).zip(words)` | Made | a reading of the code: the same numbers, no cast, nothing silenced |
| 12 | How do callers read a Folder or NameRef? | Reciprocal From conversions preserve the borrowed text. Display and Folder’s AsRef<Path> are retained. | Made | structure, opaque text values |
| 13 | Where do tests obtain a writer? | Test this crate directly with local mocks. All test code is private and the crate declares no Cargo features. | Accepted | Owner D8: "crates should be self contained" / "we should just assume that contract is correct and we're just running that crate" |
| 14 | When do measured upgrades land? | Apply upgrades.md from the first implementation. Section 4 shares the prepared subset; relations supplies catalog inputs. Section 7 keeps whole fills over the general catalog; benchmarks lands the I001 rewrite and proves the §7.4 targets in this build. | Accepted | Owner D7: "i thought we were aligning on moving the speed upgrades in right off the bat" |

## 11. Open items and not checked

| Item | Owner | Why it is open |
|---|---|---|
| How many times per file `packet.rs:127` calls `columns` on dagster or fastapi | execute | not counted; the static slice removes the allocation whatever the count |
| Upgrade §7 remainder | benchmarks, owner | Measure the remaining evaluation cost after the query rewrite. General join and regex levers remain open. Reintroducing named import relations requires an owner decision. |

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
