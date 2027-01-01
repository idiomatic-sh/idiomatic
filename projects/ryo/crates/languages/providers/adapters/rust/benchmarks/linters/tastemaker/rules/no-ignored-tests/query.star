def arm0():
    id = child("ident", text = "ignore")
    return select.ast("macro-rules").has(contains("token-tree").has(prev("pound"), id.has(prev("l-brack")))).emit(id)

QUERY = query(
    [
        select.ast("path").has(parent(["path-meta", "key-value-meta", "token-tree-meta", "cfg-meta", "cfg-attr-meta", "unsafe-meta"]), child("path-segment").has(child("name-ref").has(child("ident", text = "ignore")))).no(child("path")),
        arm0(),
    ],
)
