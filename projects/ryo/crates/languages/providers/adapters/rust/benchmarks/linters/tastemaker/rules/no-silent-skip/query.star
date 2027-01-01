def arm0():
    e = child(["continue-expr", "return-expr"])
    return select.ast(["if-expr", "let-else"]).has(child("block-expr").has(child("stmt-list").has(contains("ident", text = ["eprintln", "println", "eprint", "print", "stderr", "stdout"]), e.no(contains("ident", text = ["Err", "panic", "unreachable", "todo", "unimplemented"]))))).emit(e)

def arm1():
    e = child(["continue-expr", "return-expr"])
    return select.ast(["if-expr", "let-else"]).has(child("block-expr").has(child("stmt-list").has(contains("ident", text = ["eprintln", "println", "eprint", "print", "stderr", "stdout"]), child("expr-stmt").has(e.no(contains("ident", text = ["Err", "panic", "unreachable", "todo", "unimplemented"])))))).emit(e)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
