load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("expression", "assignment-expression")
    x = field("property", ["identifier", "literal"])
    y = field("right", "identifier", through = ("ts-as-expression", "expression"))
    p = field("parameter", "identifier", through = ("assignment-pattern", "left"))
    return select.ast("method-definition").has(
        field("key", "identifier", text = "constructor"),
        field("value", "function-expression").has(
            field("body", "block-statement").has(
                field("body", "expression-statement").has(
                    n.has(
                        field("left", "member-expression").has(field("object", "this-expression", text = "this"), x),
                        y,
                    ).no(field("left", "member-expression").has(field("property", "identifier"), child("punctuator", text = "["))),
                ),
            ).first(),
            field("params", "ts-parameter-property").has(p),
        ),
    ).has(
        n.op.is_(["=", "||=", "&&=", "??="]),
        y.text.is_(x.static_name),
        p.static_name.is_(x.static_name),
        y.text.is_(p.static_name),
    ).emit(n)

def arm1():
    n = field("expression", "assignment-expression")
    x = field("property", ["identifier", "literal"])
    y = field("right", "identifier", through = ("ts-as-expression", "expression"))
    p = field("parameter", "identifier", through = ("assignment-pattern", "left"))
    return select.ast("method-definition").has(
        field("key", "identifier", text = "constructor"),
        field("value", "function-expression").has(
            field("body", "block-statement").has(
                contains("arrow-function-expression", outside = "function-expression").has(
                    child("punctuator", text = "=>"),
                    field("body", "block-statement").has(
                        field("body", "expression-statement").has(
                            n.has(
                                field("left", "member-expression").has(field("object", "this-expression", text = "this"), x).no(field("property", "identifier"), child("punctuator", text = "[")) if False else field("left", "member-expression").has(field("object", "this-expression", text = "this"), x).no(field("property", "identifier").has(parent("member-expression").has(child("punctuator", text = "[")))),
                                y,
                            ),
                        ),
                    ).first(),
                ),
            ).first(),
            field("params", "ts-parameter-property").has(p),
        ),
    ).has(
        n.op.is_(["=", "||=", "&&=", "??="]),
        y.text.is_(x.static_name),
        p.static_name.is_(x.static_name),
        y.text.is_(p.static_name),
    ).emit(n)

def unless_prior_compound_assign():
    prev_stmt = field("body", "expression-statement").has(field("expression", "assignment-expression", op = ["+=", "-=", "*=", "/=", "%="])).first()
    n = field("expression", "assignment-expression")
    stmt = field("body", "expression-statement").has(n)
    return select.ast("block-statement").has(
        prev_stmt,
        stmt,
        stmt.start.is_(gt(prev_stmt.start)),
    ).emit(n)

def unless_class_prop_assign():
    n = contains("assignment-expression")
    return select.ast("class-body").has(
        field("body", "property-definition").has(
            contains("assignment-expression").has(field("left", "member-expression").has(field("object", "this-expression"))),
        ),
        field("body", "method-definition").has(field("key", "identifier", text = "constructor"), n),
    ).emit(n)

QUERY = query(
    [arm0(), arm1()],
    unless = [unless_prior_compound_assign(), unless_class_prop_assign()],
    suppress = suppress(["no-unnecessary-parameter-property-assignment"]),
)
