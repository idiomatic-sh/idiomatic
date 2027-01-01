load("typescript/oxlint/eslint-directives.star", "suppress")

EXPORTS = ["export-named-declaration", "export-all-declaration", "export-default-declaration"]

def arm0():
    e = field("body", "export-named-declaration").no(field("specifiers"), field("declaration"))
    other = field("body", EXPORTS, start = not_(e.start)).has(child()).first()
    return select.ast("program").has(e, other).emit(e)

QUERY = query(
    arm0(),
    suppress = suppress(["no-useless-empty-export"]),
)
