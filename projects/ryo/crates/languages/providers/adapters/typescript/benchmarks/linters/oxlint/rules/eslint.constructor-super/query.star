load("typescript/oxlint/eslint-directives.star", "suppress")

OUTSIDE_SCOPES = [
    "function-declaration",
    "function-expression",
    "arrow-function-expression",
    "class-declaration",
    "class-expression",
]
SUPER_SELECTORS = [
    flow_selector(["call-expression", "super"]),
    flow_selector(["expression-statement", "call-expression", "super"]),
    flow_selector(["expression-statement", "conditional-expression", "call-expression", "super"]),
    flow_selector(["expression-statement", "logical-expression", "call-expression", "super"], operators = [flow_step_op(1, "||")], selection = 1),
    flow_selector(["variable-declaration", "variable-declarator", "call-expression", "super"]),
    flow_selector(["variable-declarator", "call-expression", "super"]),
]

def ctor_key():
    k = field("key", ["identifier", "literal"])
    return k.has(child(["identifier-token", "string", "keyword"], matches = r"^(constructor$|[\x22\x27])|\x5c")), k

def ctor_base(fn_branch):
    ctor = field("body", "method-definition")
    k_branch, k = ctor_key()
    return ctor.has(k_branch, fn_branch).no(
        child(["keyword", "identifier-token"], text = "static"),
        child("punctuator", text = "["),
    ), ctor, k

def arm0():
    fn = field("value", "function-expression")
    cb, ctor, k = ctor_base(
        fn.has(field("body", "block-statement").no(field("body", "expression-statement").has(field("expression", "call-expression").has(field("callee", "super"))).no(after()))),
    )
    return select.ast(["class-declaration", "class-expression"]).has(
        field("super-class"),
        field("body", "class-body").has(cb),
    ).no(field("super-class", ["literal", "binary-expression"])).has(
        k.static_name.is_("constructor"),
        fn.flow_path.is_(path_count("missing", SUPER_SELECTORS)),
    ).emit(ctor)

def arm1():
    fn = field("value", "function-expression")
    cb, _, k = ctor_base(
        fn.has(field("body", "block-statement").no(field("body", "expression-statement").has(field("expression", "call-expression").has(field("callee", "super")).no(field("arguments", "call-expression").has(field("callee", "super")), field("arguments").has(contains("call-expression", outside = OUTSIDE_SCOPES).has(field("callee", "super"))))).no(after()))),
    )
    return select.ast(["class-declaration", "class-expression"]).has(
        field("super-class"),
        field("body", "class-body").has(cb),
    ).no(field("super-class", ["literal", "binary-expression"])).has(
        k.static_name.is_("constructor"),
        fn.flow_path.is_(path_count("repeated", SUPER_SELECTORS)),
    ).emit(fn)

def arm2():
    fn = field("value", "function-expression")
    first_super = field("body", "expression-statement").has(field("expression", "call-expression").has(field("callee", "super")).no(field("arguments", "call-expression").has(field("callee", "super")), field("arguments").has(contains("call-expression", outside = OUTSIDE_SCOPES).has(field("callee", "super"))))).first()
    later_stmt = field("body").has(contains("call-expression", outside = OUTSIDE_SCOPES).has(field("callee", "super")))
    cb, _, k = ctor_base(fn.has(field("body", "block-statement").has(first_super, later_stmt)))
    return select.ast(["class-declaration", "class-expression"]).has(
        field("super-class"),
        field("body", "class-body").has(cb),
    ).no(field("super-class", ["literal", "binary-expression"])).has(
        later_stmt.start.is_(gt(first_super.start)),
        k.static_name.is_("constructor"),
        fn.flow_path.is_(path_count("repeated", SUPER_SELECTORS)),
    ).emit(fn)

def arm3():
    fn = field("value", "function-expression")
    cb, ctor, k = ctor_base(
        fn.has(field("body", "block-statement").no(contains("return-statement", outside = ["labeled-statement"] + OUTSIDE_SCOPES).has(field("argument")))),
    )
    return select.ast(["class-declaration", "class-expression"]).has(
        field("super-class", "literal", text = "null"),
        field("body", "class-body").has(cb),
    ).has(
        k.static_name.is_("constructor"),
        fn.flow_path.is_(path_count("absent", SUPER_SELECTORS)),
    ).emit(ctor)

def present_arm(super_clause):
    fn = field("value", "function-expression")
    cb, _, k = ctor_base(fn.has(field("body", "block-statement")))
    return select.ast(["class-declaration", "class-expression"]).has(
        field("super-class"),
        field("body", "class-body").has(cb),
        super_clause,
    ).has(
        k.static_name.is_("constructor"),
        fn.flow_path.is_(path_count("present", SUPER_SELECTORS)),
    ).emit(fn)

def unless_after_overload(emit_fn):
    overload = field("body", "method-definition").has(field("value", "ts-empty-body-function-expression")).no(child(["keyword", "identifier-token"], text = "static")).first()
    fn = field("value", "function-expression")
    ctor = field("body", "method-definition").has(fn)
    return select.ast("class-body").has(
        overload,
        ctor,
        ctor.start.is_(gt(overload.start)),
    ).emit(fn if emit_fn else ctor)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        present_arm(field("super-class", ["literal", "binary-expression"])),
        present_arm(field("super-class", "assignment-expression").has(field("operator", "punctuator", matches = not_(r"^(=|&&=|[|][|]=|[?][?]=)$")))),
        present_arm(field("super-class", ["assignment-expression", "logical-expression"]).has(field("operator", "punctuator", matches = r"^(=|&&=?)$"), field("right", "literal"))),
        present_arm(field("super-class", "sequence-expression").has(field("expressions", "literal").no(before()))),
    ],
    unless = [unless_after_overload(False), unless_after_overload(True)],
    suppress = suppress(["constructor-super"]),
)
