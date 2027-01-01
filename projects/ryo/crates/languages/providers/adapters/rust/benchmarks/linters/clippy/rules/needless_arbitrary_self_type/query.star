def arm0():
    start = child(["name", "mut-kw"])
    t = field("ty", "path-type", text = "Self")
    return select.ast("self-param").has(start.first(), t).emit(start).span(start, t)

def arm1():
    n = field("name", "name")
    t = field("ty", "ref-type")
    return select.ast("self-param").has(n, t.has(child("path-type", text = "Self"))).no(child("mut-kw")).emit(n).span(n, t)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress_scoped("clippy::needless_arbitrary_self_type,clippy::complexity,clippy::all"),
)
