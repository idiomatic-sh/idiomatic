load("python/ruff/noqa-directives.star", "suppress")

FN_LAMBDA = ["function-def", "async-function-def", "lambda"]
COMP_KINDS = ["list-comp", "set-comp", "dict-comp", "generator-exp"]
COMP_CLS = ["class-def"] + COMP_KINDS

def arm0_outer():
    return select.ast("await").no(
        ancestor(FN_LAMBDA, outside = "class-def"),
        ancestor("call-arguments", outside = COMP_CLS).has(parent("class-def").has(parent(["function-def", "async-function-def"]))),
        ancestor("generator-exp", outside = "class-def"),
    )

def arm0_fn_header(fld):
    a = contains("await", outside = "class-def")
    return select.ast(FN_LAMBDA).no(ancestor(FN_LAMBDA, outside = "class-def")).has(field(fld).has(a)).emit(a)

def arm0_fn_dec():
    a = contains("await", outside = "class-def")
    return select.ast(["function-def", "async-function-def"]).no(ancestor(FN_LAMBDA, outside = "class-def")).has(field("decorator-list", "decorator").has(a)).emit(a)

def arm0_gen_first_iter():
    a = contains("await", outside = "class-def")
    return select.ast("generator-exp").no(ancestor(FN_LAMBDA, outside = "class-def")).has(
        field("generators", "comprehension").no(after("comprehension")).has(field("iter").has(a)),
    ).emit(a)

def arm0_gen_first_iter_direct():
    a = field("iter", "await")
    return select.ast("generator-exp").no(ancestor(FN_LAMBDA, outside = "class-def")).has(
        field("generators", "comprehension").no(after("comprehension")).has(a),
    ).emit(a)

def arm1_outer():
    return select.ast(["yield", "yield-from"]).no(
        ancestor(FN_LAMBDA, outside = COMP_CLS),
        ancestor("call-arguments", outside = COMP_CLS).has(parent("class-def").has(parent(["function-def", "async-function-def"]))),
    )

def arm1_fn_header(fld):
    y = contains(["yield", "yield-from"], outside = COMP_CLS)
    return select.ast(FN_LAMBDA).no(ancestor(FN_LAMBDA, outside = COMP_CLS)).has(field(fld).has(y)).emit(y)

def arm1_fn_dec():
    y = contains(["yield", "yield-from"], outside = COMP_CLS)
    return select.ast(["function-def", "async-function-def"]).no(ancestor(FN_LAMBDA, outside = COMP_CLS)).has(field("decorator-list", "decorator").has(y)).emit(y)

def arm2():
    y = field("iter", ["yield", "yield-from"])
    return select.ast(COMP_KINDS).has(
        ancestor(FN_LAMBDA, outside = "class-def"),
        field("generators", "comprehension").no(after("comprehension")).has(y),
    ).emit(y)

def arm3():
    y = contains(["yield", "yield-from"], outside = COMP_CLS)
    return select.ast(COMP_KINDS).has(
        ancestor(FN_LAMBDA, outside = "class-def"),
        field("generators", "comprehension").no(after("comprehension")).has(field("iter", not_(COMP_CLS)).has(y)),
    ).emit(y)

def arm4():
    first_gen = field("generators", "comprehension").first()
    gen = field("generators", "comprehension")
    a = field("iter", "await")
    return select.ast("generator-exp").has(first_gen, gen.has(a)).has(gen.start.is_(gt(first_gen.start))).emit(a)

def arm5():
    first_gen = field("generators", "comprehension").first()
    gen = field("generators", "comprehension")
    a = contains("await", outside = "class-def")
    return select.ast("generator-exp").has(first_gen, gen.has(field("iter", not_("class-def")).has(a))).has(gen.start.is_(gt(first_gen.start))).emit(a)

QUERY = query(
    [
        arm0_outer(),
        arm0_fn_header("args"),
        arm0_fn_header("returns"),
        arm0_fn_header("type-params"),
        arm0_fn_dec(),
        arm0_gen_first_iter(),
        arm0_gen_first_iter_direct(),
        arm1_outer(),
        arm1_fn_header("args"),
        arm1_fn_header("returns"),
        arm1_fn_header("type-params"),
        arm1_fn_dec(),
    ],
    unless = [arm2(), arm3(), arm4(), arm5()],
    suppress = suppress(["F704"]),
)
