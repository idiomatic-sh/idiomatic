QUERY = query(
    select.ast("macro-call").has(child("path").has(child("path-segment").has(child("name-ref").has(child("ident", text = ["assert", "debug_assert"])))), child("token-tree").has(child(["true-kw", "false-kw"]).has(prev(["l-paren", "l-brack", "l-curly"]), next(["r-paren", "r-brack", "r-curly", "comma"])))),
)
