QUERY = query([
    select.ast("assign").has(
        field("value", "name", through = ("subscript", "value"), static_name = "rare_wrapped_sym"),
    ),
    select.ast("call").has(
        field("func", "name", through = ("attribute", "value"), static_name = "rare_chain_root"),
    ),
])
