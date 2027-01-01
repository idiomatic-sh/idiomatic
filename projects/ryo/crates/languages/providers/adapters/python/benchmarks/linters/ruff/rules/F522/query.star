load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("value", "constant")
    ka = field("arg", "identifier")
    return select.ast("call").has(
        field("func", "attribute").has(s.has(child("string-part")).first(), field("attr", "identifier", text = "format")),
        child("call-arguments").has(child("keyword").has(ka)).no(child("keyword").no(field("arg"))),
    ).has(
        s.string_decoded.matches(not_(r"\.\.")),
        distinct_count(series_value(ka.text)).is_(gt(count_matches(s.string_decoded, r"\{[a-zA-Z_][a-zA-Z0-9_]*(?:[:!}.\[]|\})"))),
    )

QUERY = query(
    arm0(),
    suppress = suppress(["F522"]),
)
