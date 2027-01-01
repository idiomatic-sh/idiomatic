def leave_fn():
    return child("fn").has(
        field("name", "name").has(child("ident", matches = r"^(?:drop|run|run_file|execute|visit|stream|finish|match_.*|stream_.*)$")),
        contains("method-call-expr").has(
            field("name-ref", "name-ref", text = "leave"),
            field("arg-list", "arg-list").has(child("ref-expr").has(child("array-expr").has(child()))),
        ),
    )

QUERY = query(
    [
        select.glob(["src/**", "**/src/**"]).ast("method-call-expr").has(field("name-ref", "name-ref", text = "leave"), field("arg-list", "arg-list").has(child("ref-expr").has(child("array-expr").no(child())))),
        select.glob(["src/**", "**/src/**"]).ast("method-call-expr").has(field("name-ref", "name-ref", text = ["span", "enter", "enter_pull", "measure", "measure_with_counts", "measure_result", "measure_component", "measure_pulls"]), field("arg-list", "arg-list").has(field("args")), nearest(["for-expr", "loop-expr", "while-expr"])),
        select.glob(["src/**", "**/src/**"]).ast("method-call-expr").has(field("name-ref", "name-ref", text = ["span", "measure", "measure_with_counts", "measure_result", "measure_component", "measure_pulls"]), field("arg-list", "arg-list").has(field("args")), nearest("fn").has(field("name", "name").has(child("ident", matches = r"^(?:enter_node|leave_node|enter|leave|begin_node|open|close|accept|settle|begin|cover|check_route|paths|visit_.*|deliver_.*|leaf_.*|match_.*)$")))),
        select.glob(["**/concepts/**/service.rs", "src/concepts/**/service.rs"]).ast("method-call-expr").has(field("name-ref", "name-ref", text = ["span", "enter", "enter_pull", "measure", "measure_with_counts", "measure_result", "measure_component", "measure_pulls"]), field("arg-list", "arg-list").has(field("args")), nearest("fn").has(field("name", "name", text = not_(["prepare", "apply"])))),
        select.glob(["src/**", "**/src/**"], exclude = ["**/concepts/**/service.rs", "src/concepts/**/service.rs"]).ast("source-file"),
    ],
    unless = [
        select.glob(["src/**", "**/src/**"], exclude = ["**/concepts/**/service.rs", "src/concepts/**/service.rs"]).ast("source-file").has(leave_fn()),
        select.glob(["src/**", "**/src/**"], exclude = ["**/concepts/**/service.rs", "src/concepts/**/service.rs"]).ast("source-file").has(child("impl").has(child("assoc-item-list").has(leave_fn()))),
        select.glob(["src/**", "**/src/**"], exclude = ["**/concepts/**/service.rs", "src/concepts/**/service.rs"]).ast("source-file").has(child("module").has(child("item-list").has(leave_fn()))),
        select.glob(["src/**", "**/src/**"], exclude = ["**/concepts/**/service.rs", "src/concepts/**/service.rs"]).ast("source-file").has(child("module").has(child("item-list").has(child("impl").has(child("assoc-item-list").has(leave_fn()))))),
    ],
)
