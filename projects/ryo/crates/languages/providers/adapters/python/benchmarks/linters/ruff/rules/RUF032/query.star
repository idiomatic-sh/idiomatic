load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = select.ast("constant")
    f = field("func", ["name", "attribute"])
    return v.has(parent("call-arguments").has(parent("call").has(f))).no(after()).has(f.qualified_name.is_("decimal.Decimal"), v.numeric_float.is_(1))

def arm1():
    f = field("func", ["name", "attribute"])
    v = field("operand", "constant", through = ("unary-op", "operand", {"tag": ["plus", "minus"]}))
    return select.ast("unary-op", tag = ["plus", "minus"]).has(parent("call-arguments").has(parent("call").has(f)), v).no(after()).has(f.qualified_name.is_("decimal.Decimal"), v.numeric_float.is_(1))

QUERY = query(
    [arm0(), arm1()],
    suppress = suppress(["RUF032"]),
)
