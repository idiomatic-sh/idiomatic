load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    b = field("id", "identifier")
    n = field("id", "identifier")
    return select.ast("class-declaration").has(b, after("ts-interface-declaration").has(n)).has(n.text.is_(b.text)).emit(n)

def arm1():
    b = field("id", "identifier")
    n = field("id", "identifier")
    return select.ast("ts-interface-declaration").has(b, after("class-declaration").has(n)).has(n.text.is_(b.text)).emit(n)

def arm2():
    n = field("id", "identifier")
    b = field("id", "identifier")
    return select.ast("class-declaration").has(n, after("ts-interface-declaration").has(b)).has(n.text.is_(b.text)).emit(n)

def arm3():
    b = field("id", "identifier")
    n = field("id", "identifier")
    return select.ast("export-named-declaration").has(field("declaration", "class-declaration").has(b), after("export-named-declaration").has(field("declaration", "ts-interface-declaration").has(n))).has(n.text.is_(b.text)).emit(n)

def arm4():
    n = field("id", "identifier")
    b = field("id", "identifier")
    return select.ast("ts-interface-declaration").has(n, before("variable-declaration").has(field("declarations", "variable-declarator").has(field("init", "class-expression").has(b)))).has(n.text.is_(b.text)).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm3(),
        arm4(),
    ],
    unless = arm2(),
    suppress = suppress(["no-unsafe-declaration-merging"]),
)
