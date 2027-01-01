load("python/ruff/noqa-directives.star", "suppress")

ENV_QNS = ["os.getenv", "os.environ.get"]
NON_STR_KINDS = ["list", "tuple", "set", "dict", "list-comp", "set-comp", "dict-comp", "generator-exp", "lambda", "unary-op"]

def arm0():
    v = child("constant")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ENV_QNS),
        child("call-arguments").has(v.no(child("string-part"))),
    ).has(v.field_index.is_(1), v.text.is_(not_("None"))).emit(v)

def arm2():
    v = child(NON_STR_KINDS)
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ENV_QNS),
        child("call-arguments").has(v),
    ).has(v.field_index.is_(1)).emit(v)

def arm3():
    v = field("value", "constant")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ENV_QNS),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "default"), v.no(child("string-part")))),
    ).has(v.text.is_(not_("None"))).emit(v)

def arm5():
    v = field("value", NON_STR_KINDS)
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ENV_QNS),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "default"), v)),
    ).emit(v)

QUERY = query(
    [arm0(), arm2(), arm3(), arm5()],
    suppress = suppress(["PLW1508"]),
)
