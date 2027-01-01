def arm0():
    head = child(["visibility", "use-kw"])
    tail = child("semicolon")
    return select.ast("use").has(head.first(), contains("use-tree").has(field("path", "path").has(child("path-segment").has(child("name-ref").has(child("ident", matches = r"Unsafe|unsafe")))), child("rename").has(child("name").has(child("ident", matches = not_(r"Unsafe|unsafe"))))), tail).emit(head).span(head, tail)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::unsafe_removed_from_name,clippy::style,clippy::all"),
)
