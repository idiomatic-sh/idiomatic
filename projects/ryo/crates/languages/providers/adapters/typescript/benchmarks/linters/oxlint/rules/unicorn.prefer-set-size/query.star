load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("property", "identifier", text = "length")
    return select.ast("member-expression").has(
        n,
        field("object", "array-expression").count(field("elements"), 1).has(
            field("elements", "spread-element").has(field("argument", "new-expression").has(field("callee", "identifier", text = "Set"))),
        ),
    ).no(child("punctuator", text = "?.")).emit(n)

def arm1():
    n = field("property", "identifier", text = "length")
    return select.ast("member-expression").has(
        n,
        field("object", "call-expression").count(field("arguments"), 1).has(
            field("callee", "member-expression").has(
                child("punctuator", text = "."),
                field("object", "identifier", text = "Array"),
                field("property", "identifier", text = "from"),
            ),
            field("arguments", "new-expression").has(field("callee", "identifier", text = "Set")),
        ),
    ).no(child("punctuator", text = "?.")).emit(n)

def arm2():
    r = field("argument", "identifier")
    n = field("property", "identifier", text = "length")
    return select.ast("member-expression").has(
        n,
        field("object", "array-expression").count(field("elements"), 1).has(field("elements", "spread-element").has(r)),
    ).no(child("punctuator", text = "?.")).has(r.binding_kind.is_("const"), r.binding_depth.is_(1), r.binding_target.is_("new Set")).emit(n)

def arm3():
    r = field("arguments", "identifier")
    n = field("property", "identifier", text = "length")
    return select.ast("member-expression").has(
        n,
        field("object", "call-expression").count(field("arguments"), 1).has(
            field("callee", "member-expression").has(
                child("punctuator", text = "."),
                field("object", "identifier", text = "Array"),
                field("property", "identifier", text = "from"),
            ),
            r,
        ),
    ).no(child("punctuator", text = "?.")).has(r.binding_kind.is_("const"), r.binding_depth.is_(1), r.binding_target.is_("new Set")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["prefer-set-size"]),
)
