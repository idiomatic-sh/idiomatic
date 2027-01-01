def arm0():
    start = child("comment", matches = r"^(///([^/]|$)|/\*\*([^*]|$))")
    gap = prev("whitespace", capture = r"^([ \t]*\r?\n(?:[ \t]*\r?\n)*[ \t]*)\r?\n")
    return select.ast(["fn", "struct", "module", "impl", "trait", "enum", "union", "extern-block", "extern-crate", "macro-rules", "macro-def", "use", "const", "static", "type-alias", "macro-call"]).has(start.first(), child(["attr", "comment", "visibility", "abi", "path", "fn-kw", "struct-kw", "union-kw", "enum-kw", "mod-kw", "use-kw", "impl-kw", "trait-kw", "extern-kw", "macro-rules-kw", "macro-kw", "type-kw", "static-kw", "const-kw", "async-kw", "unsafe-kw"]).has(gap.has(prev(["attr", "comment"])).no(prev("attr").has(child(["path-meta", "token-tree-meta"]).has(child("path").has(child("path-segment").has(child("name-ref", text = "derive"))))), prev("attr").has(child(["path-meta", "token-tree-meta"]).has(child("path").has(child("path-segment").has(child("name-ref", text = "test"))))))).no(child(["path-meta", "token-tree-meta"]).has(child("path").has(child("path-segment").has(child("name-ref", text = "derive")))), child(["path-meta", "token-tree-meta"]).has(child("path").has(child("path-segment").has(child("name-ref", text = "test"))))).last()).no(parent("extern-item-list")).has(start.end.is_(le(gap.start))).emit(start).span(start, gap).suppress(suppress_scoped("clippy::empty_line_after_doc_comments,clippy::suspicious,clippy::all"))

def arm1():
    n = select.ast("comment", matches = r"^//[^/]")
    a = after("comment", matches = r"^///(?:[^/]|$)")
    item = before(["fn", "struct", "module", "impl", "trait", "enum", "union", "extern-block", "extern-crate", "macro-rules", "macro-def", "use", "const", "static", "type-alias", "macro-call"])
    return n.has(a.last(), item.first()).has(between(a, n).matches(r"^\s*$"), between(n, item).matches(r"^\s*\n\s*\n\s*$")).emit(a).span(a.start, n.next_line).suppress(suppress_scoped("clippy::empty_line_after_doc_comments,clippy::suspicious,clippy::all", scope = item))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
