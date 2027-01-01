load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = select.ast(["call-expression", "new-expression"])
    return n.has(field("callee", "identifier", text = "RegExp")).no(field("arguments", "template-literal")).has(n.pattern_issue.is_(n.pattern_status))

QUERY = query(
    arm0(),
    suppress = suppress(["no-invalid-regexp"]),
)
