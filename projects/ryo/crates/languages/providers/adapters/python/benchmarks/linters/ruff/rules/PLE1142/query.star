load("python/ruff/noqa-directives.star", "suppress")

ASYNC_OUT = ["function-def", "class-def", "lambda"]
ASYNC_OUT_ARGS = ["function-def", "class-def", "lambda", "arguments"]

def header_await_arms(is_comp):
    arms = []
    for fld in ["returns", "type-params"]:
        t = contains("comprehension", outside = ASYNC_OUT).has(child("name-token", text = "async"), parent(["list-comp", "set-comp", "dict-comp"])) if is_comp else contains("await", outside = ASYNC_OUT)
        arms.append(select.ast("async-function-def").has(field(fld).has(t.no(ancestor("constant")))).emit(t))
    t_dec = contains("comprehension", outside = ASYNC_OUT).has(child("name-token", text = "async"), parent(["list-comp", "set-comp", "dict-comp"])) if is_comp else contains("await", outside = ASYNC_OUT)
    arms.append(select.ast("async-function-def").has(field("decorator-list", "decorator").has(t_dec.no(ancestor("constant")))).emit(t_dec))
    return arms

def arm0():
    return select.ast("await").no(ancestor("constant"), ancestor("async-function-def", outside = ASYNC_OUT_ARGS))

def arm1():
    return select.ast("comprehension").has(child("name-token", text = "async"), parent(["list-comp", "set-comp", "dict-comp"])).no(ancestor("constant"), ancestor("async-function-def", outside = ASYNC_OUT_ARGS))

def arm2():
    a = contains(["await", "comprehension"], outside = ASYNC_OUT)
    return select.ast("async-function-def").has(field("body", "function-def").has(field("args").has(a))).emit(a)

def arm3():
    a = contains(["await", "comprehension"], outside = ASYNC_OUT)
    return select.ast("async-function-def").has(field("body", "function-def").has(field("returns").has(a))).emit(a)

def arm4():
    a = field("elt", "await")
    return select.ast("generator-exp").has(a).emit(a)

def arm5():
    a = contains(["await", "comprehension"], outside = ASYNC_OUT)
    return select.ast("generator-exp").has(field("elt", not_(ASYNC_OUT)).has(a)).emit(a)

def arm6():
    a = field("ifs", "await")
    return select.ast("generator-exp").has(field("generators", "comprehension").has(a)).emit(a)

def arm7():
    a = contains(["await", "comprehension"], outside = ASYNC_OUT)
    return select.ast("generator-exp").has(field("generators", "comprehension").has(field("ifs", not_(ASYNC_OUT)).has(a))).emit(a)

def arm8():
    first_gen = field("generators", "comprehension").first()
    gen = field("generators", "comprehension")
    a = field("iter", "await")
    return select.ast("generator-exp").has(first_gen, gen.has(a)).has(gen.start.is_(gt(first_gen.start))).emit(a)

def arm9():
    first_gen = field("generators", "comprehension").first()
    gen = field("generators", "comprehension")
    a = contains(["await", "comprehension"], outside = ASYNC_OUT)
    return select.ast("generator-exp").has(first_gen, gen.has(field("iter", not_(ASYNC_OUT)).has(a))).has(gen.start.is_(gt(first_gen.start))).emit(a)

QUERY = query(
    [
        select.ast(["async-for", "async-with"]).no(ancestor("async-function-def", outside = ASYNC_OUT)),
        arm0(),
        arm1(),
    ] + header_await_arms(False) + header_await_arms(True),
    unless = [
        select.ast(["await", "comprehension"]).has(ancestor("call-arguments", outside = ASYNC_OUT).has(parent("class-def").has(parent("async-function-def")))),
        arm2(),
        arm3(),
        select.ast(["await", "comprehension"]).has(ancestor("decorator").has(parent(["function-def", "class-def"]).has(parent("async-function-def")))),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
    ],
    suppress = suppress(["PLE1142"]),
)
