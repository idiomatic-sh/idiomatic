def arm0():
    start = child("attr")
    gap = prev("whitespace", capture = r"^([ \t]*\r?\n(?:[ \t]*\r?\n)*[ \t]*)\r?\n")
    return select.ast(["fn", "struct", "module", "impl", "trait", "enum", "union", "extern-block", "extern-crate", "macro-rules", "macro-def", "use", "const", "static", "type-alias", "macro-call"]).has(start.no(child("token-tree-meta").has(child("path").has(child("path-segment").has(child("name-ref", text = "warn"))))).first(), child(["attr", "comment", "visibility", "abi", "path", "fn-kw", "struct-kw", "union-kw", "enum-kw", "mod-kw", "use-kw", "impl-kw", "trait-kw", "extern-kw", "macro-rules-kw", "macro-kw", "type-kw", "static-kw", "const-kw", "async-kw", "unsafe-kw"]).has(gap.has(prev(["attr", "comment"])).no(prev("attr").has(child(["path-meta", "token-tree-meta"]).has(child("path").has(child("path-segment").has(child("name-ref", text = "derive"))))), prev("attr").has(child(["path-meta", "token-tree-meta"]).has(child("path").has(child("path-segment").has(child("name-ref", text = "test"))))))).no(child(["path-meta", "token-tree-meta"]).has(child("path").has(child("path-segment").has(child("name-ref", text = "derive")))), child(["path-meta", "token-tree-meta"]).has(child("path").has(child("path-segment").has(child("name-ref", text = "test"))))).last()).no(parent("extern-item-list")).has(start.end.is_(le(gap.start))).emit(start).span(start, gap)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::empty_line_after_outer_attr,clippy::suspicious,clippy::all"),
)
