load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("identifier-token")
    return select.glob("**", path_matches = r"\.[cm]?tsx?$").ast("variable-declarator").has(field("id", "identifier").has(n), field("init", "this-expression")).emit(n)

def arm1():
    n = field("left", "identifier")
    return select.glob("**", path_matches = r"\.[cm]?tsx?$").ast("assignment-expression").has(n, field("right", "this-expression")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["no-this-alias"]),
)
