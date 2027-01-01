def arm0():
    n = field("pat", "ident-pat")
    return select.ast("fn").has(child("param-list").has(field("params", "param").has(n.has(child("ref-kw")))), field("body", "block-expr")).emit(n)

def arm1():
    n = field("pat", "ident-pat")
    return select.ast("let-stmt").has(n.has(child("ref-kw")).no(child("at")), field("initializer")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress_scoped("clippy::toplevel_ref_arg,clippy::style,clippy::all"),
)
