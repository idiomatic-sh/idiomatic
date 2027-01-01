QUERY = query(
    select.ast("name", binding_reads = 0, binding_depth = gt(0)).has(
        declaration("alias"),
    )
)
