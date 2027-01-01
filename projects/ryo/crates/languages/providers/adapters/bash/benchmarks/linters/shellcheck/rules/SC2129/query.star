load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    d3 = field("destination", ["word", "string", "raw-string"])
    d2 = field("destination", ["word", "string", "raw-string"])
    d1 = field("destination", ["word", "string", "raw-string"])
    r1 = prior("redirected-statement")
    return select.ast("redirected-statement").has(
        parent(["program", "compound-statement", "do-group", "if-statement"]),
        field("redirect", "file-redirect", static_name = ">>").has(d3.first()),
        prior("redirected-statement").has(
            field("redirect", "file-redirect", static_name = ">>").has(d2.first()).first(),
            r1.has(field("redirect", "file-redirect", static_name = ">>").has(d1.first()).first()),
        ),
    ).has(d1.expression_key.is_(d2.expression_key), d2.expression_key.is_(d3.expression_key)).emit(r1)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2129"]),
)
