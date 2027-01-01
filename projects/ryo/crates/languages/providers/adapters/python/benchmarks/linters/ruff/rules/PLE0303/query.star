load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    r = field("body", "return")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), r.no(field("value")))).emit(r)

def arm1():
    r = contains("return", outside = ["function-def", "async-function-def", "class-def"])
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", not_(["function-def", "async-function-def", "class-def"])).has(r.no(field("value"))))).emit(r)

def arm2():
    mn = field("name", "identifier", text = "__len__")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(mn).no(field("body", "return"), field("body", "raise"), field("body", "pass"), field("body", "expr").has(field("value", "constant")), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains("return", outside = ["function-def", "async-function-def", "class-def"])))).emit(mn)

def arm3(branch):
    r = field("value", "if-exp")
    v = field("body", ["constant", "unary-op", "list", "tuple", "set", "dict", "joined-str", "list-comp", "set-comp", "dict-comp", "generator-exp", "lambda"])
    base = select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", "return").has(r.has(v))))
    if branch == 0:
        return base.has(v.numeric_float.is_(1)).emit(r)
    elif branch == 1:
        return base.has(v.text.is_(["None", "..."])).emit(r)
    elif branch == 2:
        return base.has(v.op.is_("minus")).emit(r)
    elif branch == 3:
        return base.has(v.text.ends_with("j")).emit(r)
    else:
        return base.has(v.text.ends_with("J")).emit(r)

def arm4(branch):
    r = field("value", "if-exp")
    v = field("orelse", ["constant", "unary-op", "list", "tuple", "set", "dict", "joined-str", "list-comp", "set-comp", "dict-comp", "generator-exp", "lambda"])
    base = select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", "return").has(r.has(v))))
    if branch == 0:
        return base.has(v.numeric_float.is_(1)).emit(r)
    elif branch == 1:
        return base.has(v.text.is_(["None", "..."])).emit(r)
    elif branch == 2:
        return base.has(v.op.is_("minus")).emit(r)
    elif branch == 3:
        return base.has(v.text.ends_with("j")).emit(r)
    else:
        return base.has(v.text.ends_with("J")).emit(r)

def arm5():
    r = field("value", "if-exp")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", "return").has(r.has(field("body", "constant").has(child(["string-part", "bytes-part"])))))).emit(r)

def arm6():
    r = field("value", "if-exp")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", "return").has(r.has(field("orelse", "constant").has(child(["string-part", "bytes-part"])))))).emit(r)

def arm7():
    v = field("value", "unary-op", tag = "minus")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains("return", outside = ["function-def", "async-function-def", "class-def"]).has(v)))).emit(v)

def arm8():
    v = field("value", "unary-op", tag = "minus")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", "return").has(v))).emit(v)

def arm9():
    v = field("value", ["list", "tuple", "set", "dict", "joined-str", "list-comp", "set-comp", "dict-comp", "generator-exp", "lambda"])
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", "return").has(v))).emit(v)

def arm10():
    v = field("value", ["list", "tuple", "set", "dict", "joined-str", "list-comp", "set-comp", "dict-comp", "generator-exp", "lambda"])
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains("return", outside = ["function-def", "async-function-def", "class-def"]).has(v)))).emit(v)

def arm11(branch):
    v = field("value", "constant")
    base = select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", "return").has(v)))
    if branch == 0:
        return base.has(v.numeric_float.is_(1)).emit(v)
    elif branch == 1:
        return base.has(v.text.is_(["None", "..."])).emit(v)
    elif branch == 2:
        return base.has(v.text.ends_with("j")).emit(v)
    else:
        return base.has(v.text.ends_with("J")).emit(v)

def arm12():
    v = field("value", "constant")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", "return").has(v.has(child(["string-part", "bytes-part"]))))).emit(v)

def arm13(branch):
    v = field("value", "constant")
    base = select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains("return", outside = ["function-def", "async-function-def", "class-def"]).has(v))))
    if branch == 0:
        return base.has(v.numeric_float.is_(1)).emit(v)
    elif branch == 1:
        return base.has(v.text.is_(["None", "..."])).emit(v)
    elif branch == 2:
        return base.has(v.text.ends_with("j")).emit(v)
    else:
        return base.has(v.text.ends_with("J")).emit(v)

def arm14():
    v = field("value", "constant")
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("name", "identifier", text = "__len__"), field("body", not_(["function-def", "async-function-def", "class-def"])).has(contains("return", outside = ["function-def", "async-function-def", "class-def"]).has(v.has(child(["string-part", "bytes-part"])))))).emit(v)

QUERY = query(
    [arm0(), arm1(), arm2()] + [arm3(branch) for branch in range(5)] + [arm4(branch) for branch in range(5)] + [arm5(), arm6(), arm7(), arm8(), arm9(), arm10()] + [arm11(branch) for branch in range(4)] + [arm12()] + [arm13(branch) for branch in range(4)] + [arm14()],
    suppress = suppress(["PLE0303"]),
)
