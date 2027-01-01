load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = select.ast("program")
    return n.no(
        field("body", not_(["empty-statement", "block-statement", "expression-statement"])),
        contains(not_(["empty-statement", "block-statement", "expression-statement", "literal"])),
        child("line", matches = r"^///"),
        field("body", "expression-statement").has(after().first()),
        field("body", "expression-statement").has(child("punctuator", text = "(")),
        field("body", "block-statement").has(contains("expression-statement")),
    ).has(n.end.is_(le(100)))

def arm1():
    return select.contents(capture = r"^(?s-u)(.{100})").no(
        child("program").has(field("body", not_(["empty-statement", "block-statement", "expression-statement"]))),
        contains(not_(["empty-statement", "block-statement", "expression-statement", "literal"])),
        child("line", matches = r"^///"),
        child("program").has(field("body", "expression-statement").has(after().first())),
        child("program").has(field("body", "expression-statement").has(child("punctuator", text = "("))),
        child("program").has(field("body", "block-statement").has(contains("expression-statement"))),
    )

QUERY = query(
    [arm0(), arm1()],
    suppress = suppress(["no-empty-file"]),
)
