def arm0():
    s = child("string", matches = r"^(?:r#*)?\x22TM:")
    return select.ast("macro-call").has(child("path").has(child("path-segment").has(child("name-ref").has(child("ident", text = "compile_error")))), child("token-tree").has(s)).emit(s)

def arm1():
    s = child("string", matches = r"^(?:r#*)?\x22TM:")
    return select.ast("token-tree").has(prior("bang").has(prior("ident", text = "compile_error")), s).emit(s)

QUERY = query(
    [
        arm0(),
        arm1(),
        select.ast("comment", matches = r"^//[ \t]*TM: remove before review\."),
    ],
)
