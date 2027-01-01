load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("keyword", text = "with")
    return select.glob("**", path_matches = r"\.(?:c?js|jsx)$").ast("with-statement").has(n).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-with"]),
)
