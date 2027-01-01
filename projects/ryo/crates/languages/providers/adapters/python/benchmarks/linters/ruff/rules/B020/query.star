load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("target", "name")
    i = field("iter", "name")
    return select.ast(["for", "async-for"]).has(t, i).has(t.static_name.is_(i.static_name)).emit(t)

def arm1():
    t = field("target", "name")
    i = contains("name", outside = ["list-comp", "set-comp", "dict-comp", "generator-exp"])
    return select.ast(["for", "async-for"]).has(t, field("iter", not_(["name", "list-comp", "set-comp", "dict-comp", "generator-exp"])).has(i)).has(t.static_name.is_(i.static_name)).emit(t)

def arm2():
    t = field("target", "name")
    i = field("iter", "name")
    return select.ast(["for", "async-for"]).has(t, field("iter", ["list-comp", "set-comp", "dict-comp", "generator-exp"]).has(field("generators", "comprehension").has(i))).has(t.static_name.is_(i.static_name)).emit(t)

def arm3():
    t = field("target", "name")
    i = contains("name", outside = ["list-comp", "set-comp", "dict-comp", "generator-exp"])
    return select.ast(["for", "async-for"]).has(t, field("iter", ["list-comp", "set-comp", "dict-comp", "generator-exp"]).has(field("generators", "comprehension").has(field("iter", not_("name")).has(i)))).has(t.static_name.is_(i.static_name)).emit(t)

def arm4():
    t = contains("name")
    i = field("iter", "name")
    return select.ast(["for", "async-for"]).has(field("target", not_("name")).has(t), i).has(t.static_name.is_(i.static_name)).emit(t)

def arm5():
    t = contains("name")
    return select.ast(["for", "async-for"]).has(field("target", not_("name")).has(t), field("iter", not_(["name", "list-comp", "set-comp", "dict-comp", "generator-exp"])).has(contains("name", outside = ["list-comp", "set-comp", "dict-comp", "generator-exp"], static_name = t.static_name))).emit(t)

def arm6():
    t = contains("name")
    return select.ast(["for", "async-for"]).has(field("target", not_("name")).has(t), field("iter", ["list-comp", "set-comp", "dict-comp", "generator-exp"]).has(field("generators", "comprehension").has(field("iter", "name", static_name = t.static_name)))).emit(t)

def arm7():
    t = contains("name", outside = ["call", "subscript"])
    return select.ast(["for", "async-for"]).has(field("target", ["tuple", "list", "starred", "attribute"]).has(t, contains("name", outside = ["call", "subscript"], start = gt(t.start), static_name = t.static_name))).emit(t)

def arm8():
    t = field("target", "name")
    i = contains("name")
    return select.ast(["for", "async-for"]).has(t, field("iter").has(contains("lambda").has(field("args", "arguments").has(i)))).has(t.static_name.is_(i.static_name)).emit(t)

def arm9():
    t = field("target", "name")
    i = field("body", "name")
    return select.ast(["for", "async-for"]).has(t, field("iter").has(contains("lambda").has(i))).has(t.static_name.is_(i.static_name)).emit(t)

def arm10():
    t = field("target", "name")
    return select.ast(["for", "async-for"]).has(t, field("iter").has(contains("lambda").has(field("args", "arguments").has(contains("arg", outside = "lambda", static_name = t.static_name)), field("body").has(contains("name", static_name = t.static_name))))).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
    ],
    unless = [
        arm7(),
        arm8(),
        arm9(),
        arm10(),
    ],
    suppress = suppress(["B020"]),
)
