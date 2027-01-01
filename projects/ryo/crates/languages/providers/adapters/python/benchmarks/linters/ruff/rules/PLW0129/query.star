load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("test", "constant")
    return select.ast("assert").has(s.has(child(["string-part", "bytes-part"]))).emit(s)

def arm1():
    s = field("test", "joined-str")
    return select.ast("assert").has(s).emit(s)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PLW0129"]),
)
