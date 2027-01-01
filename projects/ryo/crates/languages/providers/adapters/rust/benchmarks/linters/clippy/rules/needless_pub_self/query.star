def arm0():
    v = child("visibility")
    return select.ast(["source-file", "item-list", "stmt-list"]).has(
        child(["fn", "struct", "module", "impl", "trait", "enum", "union", "extern-block", "extern-crate", "macro-rules", "macro-def", "use", "const", "static", "type-alias", "macro-call"]).has(
            v.has(contains("path", text = "self")),
        ),
    ).emit(v)

QUERY = query(
    arm0(),
    unless = select.ast("visibility").has(contains("colon2")),
    suppress = suppress_scoped("clippy::needless_pub_self,clippy::style,clippy::all"),
)
