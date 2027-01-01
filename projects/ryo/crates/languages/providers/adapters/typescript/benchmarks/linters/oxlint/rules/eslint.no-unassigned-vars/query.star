load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    x = field("id", "identifier")
    n = child("identifier-token")
    return select.glob("**", path_matches = not_(r"\.d\.[cm]?ts$")).ast("variable-declarator").has(x.has(n)).no(
        field("init"),
        ancestor(["for-statement", "for-of-statement", "for-in-statement", "ts-module-declaration"]),
    ).has(x.binding_value_reads.is_(gt(0)), x.binding_writes.is_(0)).emit(n)

def unless_declare():
    n = child("identifier-token")
    return select.glob("**", path_matches = not_(r"\.d\.[cm]?ts$")).ast("variable-declaration").has(
        child(["identifier-token", "keyword"], text = "declare"),
        field("declarations", "variable-declarator").has(field("id", "identifier").has(n)),
    ).emit(n)

QUERY = query(
    arm0(),
    unless = unless_declare(),
    suppress = suppress(["no-unassigned-vars"]),
)
