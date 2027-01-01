load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("string", matches = not_(r"\x5c\x5c[89]"), capture = r"(?:\x5c\x5c)*(\x5c[89])")
    return select.ast("literal").has(n).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-nonoctal-decimal-escape"]),
)
