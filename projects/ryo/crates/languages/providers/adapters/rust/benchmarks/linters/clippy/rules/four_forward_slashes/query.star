def arm0():
    n = select.ast(["fn", "struct", "module", "impl", "trait", "enum", "union", "extern-block", "extern-crate", "macro-rules", "macro-def", "use", "const", "static", "type-alias"])
    head = child(not_(["attr", "comment", "whitespace"]))
    marker = leading("comment", matches = r"^////(?:[^/!]|$)", line_head = True)
    return n.has(parent(["source-file", "item-list", "stmt-list"]), head.first(), marker.first()).emit(marker).span(marker.line_start, head.start).suppress(suppress_scoped("clippy::four_forward_slashes,clippy::suspicious,clippy::all", scope = n))

def arm1():
    n = select.ast(["fn", "struct", "module", "impl", "trait", "enum", "union", "extern-block", "extern-crate", "macro-rules", "macro-def", "use", "const", "static", "type-alias"])
    head = child(not_(["attr", "comment", "whitespace"]))
    c = child("comment", matches = r"^////(?:[^/!]|$)", line_head = True)
    return n.has(parent(["source-file", "item-list", "stmt-list"]), head.first(), c.first()).no(leading("comment", matches = r"^////(?:[^/!]|$)", line_head = True)).emit(c).span(c.line_start, head.start).suppress(suppress_scoped("clippy::four_forward_slashes,clippy::suspicious,clippy::all", scope = n))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
