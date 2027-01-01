load("python/ruff/noqa-directives.star", "suppress")

BLIND = ["builtins.Exception", "builtins.BaseException"]

def kw_named(name, val_b = None):
    base = child("keyword").has(field("arg", "identifier", text = name))
    return base if val_b == None else base.has(val_b)

def no_pytest_str_arg2():
    return child("call-arguments").has(child("constant").has(child(["string-part", "bytes-part"])).no(after("starred"), after("keyword")).count(after(), 1))

def arm0():
    return select.ast("call").has(
        field("func", "attribute", static_name = "assertRaises"),
        child("call-arguments").has(
            child(["name", "attribute"], qualified_name = BLIND).no(after()),
        ).count(child(not_("keyword")), gt(1)).no(kw_named("exception")),
    )

def arm1():
    return select.ast("call").has(
        field("func", "attribute", static_name = "assertRaises"),
        child("call-arguments").has(
            child(["name", "attribute"], qualified_name = BLIND).no(after()),
            kw_named("func").first(),
        ).no(kw_named("exception")),
    )

def arm2():
    return select.ast("call").has(
        field("func", "attribute", static_name = "assertRaises"),
        child("call-arguments").has(
            kw_named("exception", field("value", ["name", "attribute"], qualified_name = BLIND)),
            child(not_("keyword")).first(),
        ),
    )

def arm3():
    return select.ast("call").has(
        field("func", "attribute", static_name = "assertRaises"),
        child("call-arguments").has(
            kw_named("exception", field("value", ["name", "attribute"], qualified_name = BLIND)),
            kw_named("func").first(),
        ),
    )

def arm5():
    w = parent("withitem")
    return select.ast("call").has(
        field("func", "attribute", static_name = "assertRaises"),
        w.no(field("optional-vars")),
        child("call-arguments").has(child(["name", "attribute"], qualified_name = BLIND).no(after())).no(kw_named("exception")),
    ).emit(w)

def arm6():
    w = parent("withitem")
    return select.ast("call").has(
        field("func", "attribute", static_name = "assertRaises"),
        w.no(field("optional-vars")),
        child("call-arguments").has(kw_named("exception", field("value", ["name", "attribute"], qualified_name = BLIND))),
    ).emit(w)

def arm7():
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "pytest.raises"),
        child("call-arguments").has(
            child(["name", "attribute"], qualified_name = BLIND).no(after()),
        ).count(child(not_("keyword")), gt(1)).no(kw_named(["expected_exception", "match"])),
    ).no(no_pytest_str_arg2())

def arm8():
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "pytest.raises"),
        child("call-arguments").has(
            child(["name", "attribute"], qualified_name = BLIND).no(after()),
            kw_named("func").first(),
        ).no(kw_named(["expected_exception", "match"])),
    ).no(no_pytest_str_arg2())

def arm9():
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "pytest.raises"),
        child("call-arguments").has(
            kw_named("expected_exception", field("value", ["name", "attribute"], qualified_name = BLIND)),
            kw_named("func").first(),
        ).no(kw_named("match")),
    ).no(no_pytest_str_arg2())

def arm11():
    w = parent("withitem")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "pytest.raises"),
        w.no(field("optional-vars")),
        child("call-arguments").has(child(["name", "attribute"], qualified_name = BLIND).no(after())).no(kw_named(["expected_exception", "match"])),
    ).no(no_pytest_str_arg2()).emit(w)

def arm12():
    w = parent("withitem")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "pytest.raises"),
        w.no(field("optional-vars")),
        child("call-arguments").has(kw_named("expected_exception", field("value", ["name", "attribute"], qualified_name = BLIND))).no(kw_named("match")),
    ).no(no_pytest_str_arg2()).emit(w)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm5(), arm6(), arm7(), arm8(), arm9(), arm11(), arm12()],
    suppress = suppress(["B017"]),
)
