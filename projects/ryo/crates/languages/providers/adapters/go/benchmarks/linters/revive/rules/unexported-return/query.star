load("go/revive/revive-directives.star", "suppress")

WRAP_TYPES = ["pointer-type", "slice-type", "array-type", "map-type", "channel-type", "parenthesized-type"]
NON_WRAP_ANCESTORS = ["function-type", "struct-type", "interface-type", "type-arguments", "qualified-type"]

def exported_fn_name():
    fn = field("name", ["identifier", "field-identifier"])
    return fn.has(fn.static_name.matches(r"^[A-Z]")).first()

def arm0():
    ti = field("result", "type-identifier", binding_state = not_("builtin"))
    return select.glob("**", exclude = ["*_test.go", "**/*_test.go"]).ast(["function-declaration", "method-declaration"]).has(
        exported_fn_name(),
        ti.has(ti.static_name.matches(r"^[a-z]")),
    ).emit(ti)

def arm1():
    ret = field("result", WRAP_TYPES)
    ti = contains("type-identifier", binding_state = not_("builtin"))
    return select.glob("**", exclude = ["*_test.go", "**/*_test.go"]).ast(["function-declaration", "method-declaration"]).has(
        exported_fn_name(),
        ret.has(ti.has(ti.static_name.matches(r"^[a-z]")).no(ancestor(NON_WRAP_ANCESTORS))),
    ).emit(ret)

def arm2():
    ti = field("type", "type-identifier", binding_state = not_("builtin"))
    return select.glob("**", exclude = ["*_test.go", "**/*_test.go"]).ast(["function-declaration", "method-declaration"]).has(
        exported_fn_name(),
        field("result", "parameter-list").has(child("parameter-declaration").has(ti.has(ti.static_name.matches(r"^[a-z]")).first())),
    ).emit(ti)

def arm3():
    ret = field("type", WRAP_TYPES)
    ti = contains("type-identifier", binding_state = not_("builtin"))
    return select.glob("**", exclude = ["*_test.go", "**/*_test.go"]).ast(["function-declaration", "method-declaration"]).has(
        exported_fn_name(),
        field("result", "parameter-list").has(
            child("parameter-declaration").has(
                ret.has(ti.has(ti.static_name.matches(r"^[a-z]")).no(ancestor(NON_WRAP_ANCESTORS))).first()
            )
        ),
    ).emit(ret)

def unless_main_direct():
    ret = field("result")
    return select.ast("source-file").has(
        child("package-clause").has(child("package-identifier", text = "main")),
        child(["function-declaration", "method-declaration"]).has(ret),
    ).emit(ret)

def unless_main_param():
    ret = field("type")
    return select.ast("source-file").has(
        child("package-clause").has(child("package-identifier", text = "main")),
        child(["function-declaration", "method-declaration"]).has(
            field("result", "parameter-list").has(child("parameter-declaration").has(ret.first()))
        ),
    ).emit(ret)

def arm4():
    rt = contains("type-identifier")
    ret = field("result")
    return select.ast("method-declaration").has(
        field("receiver", "parameter-list").has(
            child("parameter-declaration").has(rt.has(rt.static_name.matches(r"^[a-z]")).no(ancestor("type-arguments")))
        ),
        ret,
    ).emit(ret)

def arm5():
    rt = contains("type-identifier")
    ret = field("type")
    return select.ast("method-declaration").has(
        field("receiver", "parameter-list").has(
            child("parameter-declaration").has(rt.has(rt.static_name.matches(r"^[a-z]")).no(ancestor("type-arguments")))
        ),
        field("result", "parameter-list").has(child("parameter-declaration").has(ret.first())),
    ).emit(ret)

def arm6():
    tp = field("name", "identifier")
    ti = field("result", "type-identifier")
    return select.ast("function-declaration").has(
        field("type-parameters", "type-parameter-list").has(child("type-parameter-declaration").has(tp)),
        ti,
    ).has(tp.text.is_(ti.text)).emit(ti)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3()],
    unless = [unless_main_direct(), unless_main_param(), arm4(), arm5(), arm6()],
    suppress = suppress(["unexported-return"]),
)
