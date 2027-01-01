load("python/ruff/noqa-directives.star", "suppress")

STEP_OK = [
    field("step", not_("constant")),
    field("step", "constant", text = not_(["None", "1", "True"])),
]

def test_call(recv, method, affix):
    return field("test", "call").has(
        field("func", "attribute").has(recv.first(), field("attr", "identifier", text = method)),
        child("call-arguments").has(affix.no(before(not_("keyword"))).first()).no(child("keyword")),
    )

def len_call(la):
    return field("func", ["name", "attribute"], qualified_name = "builtins.len"), child("call-arguments").has(la.no(before(not_("keyword"))).first()).no(child("keyword"))

def make_arm(is_if, is_end, mode):
    recv = field("value")
    sv = field("value")
    if mode == "const":
        affix = child("constant", string_decoded = not_("")) if is_end else child("constant")
    elif mode == "nonconst":
        affix = child(not_("constant"))
    elif mode == "nonempty_len":
        affix = child("constant", string_decoded = not_(""))
    else:
        affix = child()

    if mode == "const":
        num = field("operand", "constant") if is_end else field("lower", "constant")
        if is_end:
            sl = field("slice", "slice").has(field("upper", "unary-op", op = "-").has(num)).no(field("lower"), *STEP_OK)
        else:
            sl = field("slice", "slice").has(num).no(field("upper"), *STEP_OK)
        extra = [num.numeric_float.is_(0), num.text.is_(not_(["True", "False"])), num.numeric_value.is_(char_len(affix.string_decoded))]
    else:
        la = child()
        lf, la_args = len_call(la)
        if is_end:
            sl = field("slice", "slice").has(field("upper", "unary-op", op = "-").has(field("operand", "call").has(lf, la_args))).no(field("lower"), *STEP_OK)
        else:
            sl = field("slice", "slice").has(field("lower", "call").has(lf, la_args)).no(field("upper"), *STEP_OK)
        extra = [la.field_index.is_(0), affix.expression_key.is_(la.expression_key)]

    method = "endswith" if is_end else "startswith"
    if is_if:
        other = field("targets")
        base = select.ast("if").has(
            field("body", "assign").has(other.first()).count(field("targets"), 1).first(),
            test_call(recv, method, affix),
            field("body", "assign").has(field("value", "subscript").has(sv.first(), sl).first()).first(),
        ).no(field("orelse"), field("orelse", "elif-else-clause")).count(field("body"), 1)
    else:
        other = field("orelse")
        base = select.ast("if-exp").has(
            test_call(recv, method, affix),
            field("body", "subscript").has(sv.first(), sl).first(),
            other.first(),
        )
    return base.has(affix.field_index.is_(0), recv.expression_key.is_(sv.expression_key), recv.expression_key.is_(other.expression_key), *extra)

QUERY = query(
    [
        make_arm(False, False, "const"),
        make_arm(False, False, "any_len"),
        make_arm(False, True, "const"),
        make_arm(False, True, "nonconst"),
        make_arm(False, True, "nonempty_len"),
        make_arm(True, False, "const"),
        make_arm(True, False, "any_len"),
        make_arm(True, True, "const"),
        make_arm(True, True, "nonconst"),
        make_arm(True, True, "nonempty_len"),
    ],
    suppress = suppress(["FURB188"]),
)
