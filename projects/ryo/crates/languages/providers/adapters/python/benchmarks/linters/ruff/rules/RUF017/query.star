load("python/ruff/noqa-directives.star", "suppress")

SUM_FN = field("func", ["name", "attribute"], qualified_name = "builtins.sum")
LIST_FN = field("func", ["name", "attribute"], qualified_name = "builtins.list")
START_KW_ARG = field("arg", "identifier", text = "start")

def arm0():
    return select.ast("call").has(
        SUM_FN,
        child("call-arguments").has(
            child("list").count(field("elts"), 0).no(after("starred"), after("keyword")).count(after(), 1),
        ).no(child("keyword").has(START_KW_ARG)).first(),
    )

def arm1():
    return select.ast("call").has(
        SUM_FN,
        child("call-arguments").has(
            child("call").has(LIST_FN).no(after("starred"), after("keyword")).count(after(), 1),
        ).no(child("keyword").has(START_KW_ARG)).first(),
    )

def arm2():
    return select.ast("call").has(
        SUM_FN,
        child("call-arguments").has(
            child(not_("keyword")).first(),
            child("keyword").has(START_KW_ARG, field("value", "list").count(field("elts"), 0)),
        ).first(),
    )

def arm3():
    return select.ast("call").has(
        SUM_FN,
        child("call-arguments").has(
            child(not_("keyword")).first(),
            child("keyword").has(START_KW_ARG, field("value", "call").has(LIST_FN)),
        ).first(),
    )

def arm6():
    return select.ast("call").has(
        SUM_FN,
        child("call-arguments").has(
            child("call").has(LIST_FN, child("call-arguments").has(child())),
        ).first(),
    )

def arm7():
    return select.ast("call").has(
        SUM_FN,
        child("call-arguments").has(
            child("keyword").has(START_KW_ARG, field("value", "call").has(LIST_FN, child("call-arguments").has(child()))),
        ).first(),
    )

QUERY = query(
    [arm0(), arm1(), arm2(), arm3()],
    unless = [arm6(), arm7()],
    suppress = suppress(["RUF017"]),
)
