load("typescript/oxlint/eslint-directives.star", "suppress")

CONTAINERS = ["program", "block-statement", "switch-case", "static-block"]
UNREACHABLE_STMTS = [
    "block-statement",
    "break-statement",
    "continue-statement",
    "debugger-statement",
    "expression-statement",
    "labeled-statement",
    "return-statement",
    "switch-statement",
    "throw-statement",
    "try-statement",
    "with-statement",
    "if-statement",
    "export-default-declaration",
    "for-statement",
    "for-in-statement",
    "for-of-statement",
    "while-statement",
    "do-while-statement",
]

def arm0():
    n = select.ast(UNREACHABLE_STMTS)
    p = parent(CONTAINERS)
    return n.has(p, n.flow_reachable.is_(0), p.flow_reachable.is_(1))

def arm1():
    n = select.ast("variable-declaration")
    p = parent(CONTAINERS)
    return n.has(p, n.flow_reachable.is_(0), p.flow_reachable.is_(1)).no(child("keyword", text = "var"))

def arm2():
    n = select.ast("variable-declaration")
    p = parent(CONTAINERS)
    return n.has(
        p,
        field("declarations", "variable-declarator").has(field("init")),
        n.flow_reachable.is_(0),
        p.flow_reachable.is_(1),
    )

def unless_after_loop_if_else():
    n = select.ast(UNREACHABLE_STMTS)
    return n.has(
        parent(CONTAINERS),
        prior("if-statement").has(field("alternate")),
        after(["while-statement", "for-statement", "do-while-statement"]).first(),
    ).no(after(["return-statement", "throw-statement", "break-statement", "continue-statement"]))

QUERY = query(
    [arm0(), arm1(), arm2()],
    unless = unless_after_loop_if_else(),
    suppress = suppress(["no-unreachable"]),
)
