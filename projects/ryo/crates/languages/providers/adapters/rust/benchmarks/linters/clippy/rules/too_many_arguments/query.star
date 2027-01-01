def arm0():
    end = child(["param-list", "ret-type", "where-clause"])
    head = child(["visibility", "const-kw", "async-kw", "unsafe-kw", "abi", "fn-kw"])
    return select.ast("fn").has(
        field("param-list", "param-list").count(field("params", ["param", "self-param"]), gt(7)),
        end.last(),
        head.first(),
    ).no(
        child("abi").no(child("string", matches = r"Rust")),
        ancestor("extern-item-list"),
    ).emit(head).span(head, end)

def unless0():
    end = child(["param-list", "ret-type", "where-clause"])
    head = child(["visibility", "const-kw", "async-kw", "unsafe-kw", "abi", "fn-kw"])
    return select.ast(["impl", "trait", "extern-block"]).has(
        child(["for-kw", "extern-kw"]),
        contains("fn", outside = ["impl", "trait", "extern-block"]).has(head.first(), end.last()),
    ).emit(head).span(head, end)

QUERY = query(
    arm0(),
    unless = unless0(),
    suppress = suppress_scoped("clippy::too_many_arguments,clippy::complexity,clippy::all"),
)
