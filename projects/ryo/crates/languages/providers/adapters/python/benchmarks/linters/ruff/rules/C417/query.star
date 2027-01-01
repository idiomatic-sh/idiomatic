load("python/ruff/noqa-directives.star", "suppress")

MAP_QN = "builtins.map"
OUTER_QNS = ["builtins.list", "builtins.set", "builtins.dict"]

def simple_lambda(extra_body = None):
    lam = child("lambda")
    args = field("args", "arguments").no(field("posonlyargs"), field("kwonlyargs"), field("vararg"), field("kwarg"), contains("equal")).count(field("args"), 1)
    if extra_body != None:
        return lam, lam.has(args, extra_body).no(field("body").has(contains(["yield", "yield-from"])))
    return lam, lam.has(args).no(field("body", ["yield", "yield-from"]), field("body").has(contains(["yield", "yield-from"])))

def arm0():
    lam, lam_checked = simple_lambda()
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = MAP_QN),
        child("call-arguments").has(lam_checked).no(child("keyword")).count(child(), gt(1)),
    ).has(lam.field_index.is_(0))

def arm1():
    mc = child("call")
    lam, lam_checked = simple_lambda()
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = ["builtins.list", "builtins.set"]),
        child("call-arguments").has(
            mc.has(
                field("func", ["name", "attribute"], qualified_name = MAP_QN),
                child("call-arguments").has(lam_checked).no(child("keyword")).count(child(), gt(1)),
            ).no(before(), after()),
        ).no(child("keyword")),
    ).has(mc.field_index.is_(0), lam.field_index.is_(0))

def arm2():
    mc = child("call")
    lam, lam_checked = simple_lambda(field("body", ["tuple", "list"]).count(field("elts"), 2))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.dict"),
        child("call-arguments").has(
            mc.has(
                field("func", ["name", "attribute"], qualified_name = MAP_QN),
                child("call-arguments").has(lam_checked).no(child("keyword")).count(child(), gt(1)),
            ).no(before(), after()),
        ).no(child("keyword")),
    ).has(mc.field_index.is_(0), lam.field_index.is_(0))

def arm3():
    mc = child("call")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = OUTER_QNS),
        child("call-arguments").has(
            mc.has(field("func", ["name", "attribute"], qualified_name = MAP_QN)).no(before(), after()),
        ).no(child("keyword")),
    ).has(mc.field_index.is_(0)).emit(mc)

def arm4():
    lam = child("lambda")
    p = contains("arg")
    inner = ancestor("lambda")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = MAP_QN),
        child("call-arguments").has(
            lam.has(
                field("args", "arguments").has(p.first()),
                field("body").has(contains("name", binding_id = p.binding_id).has(inner.first()).first()).first(),
            ),
        ),
    ).has(lam.field_index.is_(0), inner.start.is_(gt(lam.start)))

def arm5():
    lam = child("lambda")
    p = contains("arg")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = MAP_QN),
        child("call-arguments").has(
            lam.has(
                field("args", "arguments").has(p.first()),
                field("body", "lambda").has(contains("name", binding_id = p.binding_id).first()).first(),
            ),
        ),
    ).has(lam.field_index.is_(0))

def arm6():
    lam = child("lambda")
    p = contains("arg")
    inner = ancestor("lambda")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = OUTER_QNS),
        child("call-arguments").has(
            child("call").has(
                field("func", ["name", "attribute"], qualified_name = MAP_QN),
                child("call-arguments").has(
                    lam.has(
                        field("args", "arguments").has(p.first()),
                        field("body").has(contains("name", binding_id = p.binding_id).has(inner.first()).first()).first(),
                    ),
                ),
            ),
        ),
    ).has(lam.field_index.is_(0), inner.start.is_(gt(lam.start)))

def arm7():
    lam = child("lambda")
    p = contains("arg")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = OUTER_QNS),
        child("call-arguments").has(
            child("call").has(
                field("func", ["name", "attribute"], qualified_name = MAP_QN),
                child("call-arguments").has(
                    lam.has(
                        field("args", "arguments").has(p.first()),
                        field("body", "lambda").has(contains("name", binding_id = p.binding_id).first()).first(),
                    ),
                ),
            ),
        ),
    ).has(lam.field_index.is_(0))

def arm8():
    it = child(["starred", "named-expr"])
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = MAP_QN),
        child("call-arguments").has(it),
    ).has(it.field_index.is_(gt(0)))

def arm9():
    it = child()
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = MAP_QN),
        child("call-arguments").has(it.has(contains("named-expr"))),
    ).has(it.field_index.is_(gt(0)))

def arm10():
    it = child(["starred", "named-expr"])
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = OUTER_QNS),
        child("call-arguments").has(
            child("call").has(
                field("func", ["name", "attribute"], qualified_name = MAP_QN),
                child("call-arguments").has(it),
            ),
        ),
    ).has(it.field_index.is_(gt(0)))

def arm11():
    it = child()
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = OUTER_QNS),
        child("call-arguments").has(
            child("call").has(
                field("func", ["name", "attribute"], qualified_name = MAP_QN),
                child("call-arguments").has(it.has(contains("named-expr"))),
            ),
        ),
    ).has(it.field_index.is_(gt(0)))

QUERY = query(
    [arm0(), arm1(), arm2()],
    unless = [arm3(), arm4(), arm5(), arm6(), arm7(), arm8(), arm9(), arm10(), arm11()],
    suppress = suppress(["C417"]),
)
