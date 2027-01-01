load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("callee", "member-expression")
    r = child("regular-expression", matches = r"^/(?:\^(?:[^.$^*+?()\x5b\x5c|]|\x5c[^a-zA-Z0-9])*|(?:[^.$^*+?()\x5b\x5c|]|\x5c[^a-zA-Z0-9])*\$)/[gy]*$")
    return select.ast("call-expression").has(n.has(field("object", "literal").has(r.has(r.text.matches(not_(r"\{[0-9]+(,[0-9]*)?\}")))), field("property", "identifier", text = "test"))).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["prefer-string-starts-ends-with"]),
)
