def arm0():
    c = field("receiver", "call-expr")
    return select.ast("method-call-expr").has(c.has(child("path-expr").has(contains("ident", text = "read_dir"))), field("name-ref", "name-ref", text = ["into_iter", "ok", "flatten", "unwrap_or_default", "unwrap_or", "unwrap_or_else"])).emit(c)

def arm1():
    c = child("call-expr")
    return select.ast("let-stmt").has(child("let-else"), c.has(child("path-expr").has(contains("ident", text = "read_dir")))).emit(c)

def arm2():
    c = child("call-expr")
    return select.ast("let-expr").has(c.has(child("path-expr").has(contains("ident", text = "read_dir")))).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
)
