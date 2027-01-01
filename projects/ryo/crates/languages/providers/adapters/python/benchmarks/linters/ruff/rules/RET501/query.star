load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
DEF_OUT = ["function-def", "async-function-def", "class-def"]
PROP_DECS = [
    "builtins.property",
    "enum.property",
    "functools.cached_property",
    "abc.abstractproperty",
    "types.DynamicClassAttribute",
]

def fn_no_prop_or_ret(fn):
    return fn.no(
        field("returns", text = not_("None")),
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = PROP_DECS)),
        field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = PROP_DECS))),
        field("body", "return").has(field("value", text = not_("None"))),
    )

def arm_direct():
    r = field("body", "return").has(field("value", "constant", text = "None"))
    return fn_no_prop_or_ret(select.ast(FN_KINDS).has(r)).count(field("body"), gt(1)).emit(r)

def arm_nested():
    r = contains("return", outside = DEF_OUT).has(field("value", "constant", text = "None"))
    return fn_no_prop_or_ret(select.ast(FN_KINDS).has(field("body", not_(DEF_OUT)).has(r))).emit(r)

def unless_nested_ret_val():
    r = contains("return", outside = DEF_OUT).has(field("value", "constant", text = "None"))
    return select.ast(FN_KINDS).has(
        r,
        contains("return", outside = DEF_OUT, scope_id = r.scope_id).has(field("value", text = not_("None"))).first(),
    ).emit(r)

def unless_nested_yield():
    r = contains("return", outside = DEF_OUT).has(field("value", "constant", text = "None"))
    return select.ast(FN_KINDS).has(
        r,
        field("body", not_(DEF_OUT)).has(contains(["yield", "yield-from"], outside = DEF_OUT)).first(),
    ).emit(r)

def unless_direct_yield():
    r = contains("return", outside = DEF_OUT).has(field("value", "constant", text = "None"))
    return select.ast(FN_KINDS).has(
        r,
        field("body", "expr").has(field("value", ["yield", "yield-from"])).first(),
    ).emit(r)

def unless_nested_def_arg_yield():
    r = contains("return", outside = DEF_OUT).has(field("value", "constant", text = "None"))
    return select.ast(FN_KINDS).has(
        r,
        field("body", FN_KINDS).has(field("args", "arguments").has(contains(["yield", "yield-from"], outside = DEF_OUT))).first(),
    ).emit(r)

def unless_direct_nested_def_ret_yield():
    r = field("body", "return").has(field("value", "constant", text = "None"))
    return select.ast(FN_KINDS).has(
        r,
        field("body", FN_KINDS).has(field("returns").has(contains(["yield", "yield-from"], outside = DEF_OUT))).first(),
    ).emit(r)

def unless_direct_nested_def_ret_yield_direct():
    r = field("body", "return").has(field("value", "constant", text = "None"))
    return select.ast(FN_KINDS).has(
        r,
        field("body", FN_KINDS).has(field("returns", ["yield", "yield-from"])).first(),
    ).emit(r)

QUERY = query(
    [arm_direct(), arm_nested()],
    unless = [
        unless_nested_ret_val(),
        unless_nested_yield(),
        unless_direct_yield(),
        unless_nested_def_arg_yield(),
        unless_direct_nested_def_ret_yield(),
        unless_direct_nested_def_ret_yield_direct(),
    ],
    suppress = suppress(["RET501"]),
)
