load("python/ruff/noqa-directives.star", "suppress")

SCOPES = ["function-def", "async-function-def", "class-def"]

def arm0():
    gn = field("names", "identifier")
    nln = field("names", "identifier", text = gn.text)
    return select.ast(SCOPES).has(
        contains("global", outside = SCOPES).has(gn),
        contains("nonlocal", outside = SCOPES).has(nln),
    ).no(
        contains("global", outside = SCOPES).has(field("names", "identifier", text = gn.text, start = gt(gn.start))),
    ).emit(gn).keyed(nln)

QUERY = query(
    arm0(),
    suppress = suppress(["PLE0115"]),
)
