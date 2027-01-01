load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("properties", "property")
    a = field("key", "identifier")
    b = field("value", "identifier")
    return select.ast("object-pattern").has(n.has(child("punctuator", text = ":"), a, b)).has(a.text.is_(b.text), a.start.is_(not_(b.start))).emit(n)

def arm1():
    a = field("imported", "identifier")
    n = field("local", "identifier")
    return select.ast("import-specifier").has(child("identifier-token", text = "as"), a, n).has(a.text.is_(n.text), a.start.is_(not_(n.start))).emit(n)

def arm2():
    n = field("local", "identifier")
    a = field("exported", "identifier")
    return select.ast("export-specifier").has(child("identifier-token", text = "as"), n, a).has(a.text.is_(n.text), a.start.is_(not_(n.start))).emit(n)

def arm3():
    n = field("properties", "property")
    a = field("key", "identifier")
    b = field("left", "identifier")
    return select.ast("object-pattern").has(n.has(child("punctuator", text = ":"), a, field("value", "assignment-pattern").has(b))).has(a.text.is_(b.text), a.start.is_(not_(b.start))).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["no-useless-rename"]),
)
