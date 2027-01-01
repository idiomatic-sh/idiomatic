load("python/ruff/noqa-directives.star", "suppress")

RUN_FN = field("func", ["name", "attribute"], qualified_name = "subprocess.run")

def arm0():
    return select.ast("call").has(
        RUN_FN,
        child("call-arguments").has(
            child("keyword", static_name = "stdout").has(field("arg", "identifier"), field("value", ["name", "attribute"], qualified_name = "subprocess.PIPE").first()).first(),
            child("keyword", static_name = "stderr").has(field("arg", "identifier"), field("value", ["name", "attribute"], qualified_name = "subprocess.PIPE").first()).first(),
        ).first(),
    )

def arm2():
    kw1 = child("keyword", static_name = ["stdout", "stderr"])
    return select.ast("call").has(
        RUN_FN,
        child("call-arguments").has(
            kw1.has(field("arg", "identifier"), field("value", not_(["name", "attribute"])).first()),
            child("keyword", static_name = kw1.static_name, start = gt(kw1.start)).has(field("arg", "identifier")).first(),
        ).first(),
    )

def arm3():
    kw1 = child("keyword", static_name = ["stdout", "stderr"])
    return select.ast("call").has(
        RUN_FN,
        child("call-arguments").has(
            kw1.has(field("arg", "identifier"), field("value", ["name", "attribute"], qualified_name = not_("subprocess.PIPE")).first()),
            child("keyword", static_name = kw1.static_name, start = gt(kw1.start)).has(field("arg", "identifier")).first(),
        ).first(),
    )

QUERY = query(
    arm0(),
    unless = [arm2(), arm3()],
    suppress = suppress(["UP022"]),
)
