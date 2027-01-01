load("typescript/oxlint/eslint-directives.star", "suppress")

OUTSIDE_SCOPES = [
    "function-declaration",
    "function-expression",
    "arrow-function-expression",
    "class-declaration",
    "class-expression",
]

def arm0():
    base = field("super-class")
    ctor = field("body", "method-definition")
    k = field("key", ["identifier", "literal"])
    fn = field("value", "function-expression")
    return select.ast(["class-declaration", "class-expression"]).has(
        base,
        field("body", "class-body").has(
            ctor.has(
                k.has(child(["identifier-token", "string", "keyword"], matches = r"^(constructor$|[\x22\x27])|\x5c")),
                fn.has(field("body", "block-statement").no(field("body", "expression-statement").has(field("expression", "call-expression").has(field("callee", "super")).no(field("arguments", ["this-expression", "super"]), field("arguments").has(contains(["this-expression", "super"], outside = OUTSIDE_SCOPES)))).no(after()))),
            ).no(child(["keyword", "identifier-token"], text = "static"), child("punctuator", text = "[")),
        ),
    ).has(
        k.static_name.is_("constructor"),
        base.text.is_(not_("null")),
        fn.flow_path.is_(path_before(["this-expression", "super"], "call-expression", "super")),
    ).emit(ctor)

def arm1():
    base = field("super-class")
    ctor = field("body", "method-definition")
    k = field("key", ["identifier", "literal"])
    fn = field("value", "function-expression")
    return select.ast(["class-declaration", "class-expression"]).has(
        base,
        field("body", "class-body").has(
            ctor.has(
                k.has(child(["identifier-token", "string", "keyword"], matches = r"^(constructor$|[\x22\x27])|\x5c")),
                fn.has(
                    field("params").has(contains(["this-expression", "super"], outside = OUTSIDE_SCOPES)),
                    field("body", "block-statement").has(field("body", "expression-statement").has(field("expression", "call-expression").has(field("callee", "super")).no(field("arguments", ["this-expression", "super"]), field("arguments").has(contains(["this-expression", "super"], outside = OUTSIDE_SCOPES)))).first()),
                ),
            ).no(child(["keyword", "identifier-token"], text = "static"), child("punctuator", text = "[")),
        ),
    ).has(
        k.static_name.is_("constructor"),
        base.text.is_(not_("null")),
        fn.flow_path.is_(path_before(["this-expression", "super"], "call-expression", "super")),
    ).emit(ctor)

def unless_after_overload():
    overload = field("body", "method-definition").has(field("value", "ts-empty-body-function-expression")).no(child(["keyword", "identifier-token"], text = "static")).first()
    ctor = field("body", "method-definition")
    return select.ast("class-body").has(
        overload,
        ctor,
        ctor.start.is_(gt(overload.start)),
    ).emit(ctor)

QUERY = query(
    [arm0(), arm1()],
    unless = unless_after_overload(),
    suppress = suppress(["no-this-before-super"]),
)
