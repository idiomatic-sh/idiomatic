load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p = select.ast("pragma")
    return p.has(before_same("expression_key", "pragma")).has(p.static_name.is_("LANGUAGE"))

QUERY = query(
    arm0(),
    suppress = suppress(["Use fewer LANGUAGE pragmas"]),
)
