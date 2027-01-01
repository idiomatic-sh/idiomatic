load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    w = field("left", "identifier")
    n = child("identifier-token")
    return select.ast(["assignment-expression", "for-in-statement", "for-of-statement"]).has(w.has(n)).has(w.binding_kind.is_(["const", "using"]), w.binding_access.is_(not_("read")), n.binding_declaration.is_("primary")).emit(n).keyed(w)

def arm1():
    w = field("argument", "identifier")
    n = child("identifier-token")
    return select.ast("update-expression").has(w.has(n)).has(w.binding_kind.is_(["const", "using"]), w.binding_access.is_(not_("read")), n.binding_declaration.is_("primary")).emit(n).keyed(w)

def arm2():
    w = contains("identifier")
    n = child("identifier-token")
    return select.ast("assignment-expression").has(field("left", ["array-pattern", "object-pattern"]).has(w.has(n))).has(w.binding_kind.is_(["const", "using"]), w.binding_access.is_(not_("read")), n.binding_declaration.is_("primary")).emit(n).keyed(w)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["no-const-assign"]),
)
