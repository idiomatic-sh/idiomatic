load("typescript/oxlint/eslint-directives.star", "suppress")

TYPED_ARRAYS = [
    "Int8Array",
    "Uint8Array",
    "Uint8ClampedArray",
    "Int16Array",
    "Uint16Array",
    "Int32Array",
    "Uint32Array",
    "Float16Array",
    "Float32Array",
    "Float64Array",
    "BigInt64Array",
    "BigUint64Array",
]
ARRAY_METHODS = [
    "map",
    "filter",
    "flat",
    "flatMap",
    "slice",
    "concat",
    "split",
    "copyWithin",
    "splice",
    "with",
    "toSorted",
    "toReversed",
    "toSpliced",
]

def arr_single_spread(arg_branch, extra_no_parent_spread = False):
    n = child("punctuator", text = "...")
    p = parent("array-expression").count(field("elements"), 1)
    if extra_no_parent_spread:
        p = p.no(parent("spread-element"))
    return select.ast("spread-element").has(n, p, arg_branch).emit(n)

def obj_single_spread(arg_branch):
    n = child("punctuator", text = "...")
    return select.ast("spread-element").has(
        n,
        parent("object-expression").count(field("properties"), 1),
        arg_branch,
    ).emit(n)

def single_elem_arr(n):
    return field("elements", "spread-element").has(n)

def arm0():
    n = child("punctuator", text = "...")
    return select.ast("spread-element").has(n, parent("array-expression"), field("argument", "array-expression")).emit(n)

def arm1():
    n = child("punctuator", text = "...")
    return select.ast("spread-element").has(n, parent("object-expression"), field("argument", "object-expression")).emit(n)

def arm2():
    n = child("punctuator", text = "...")
    return select.ast("spread-element").has(n, parent(["call-expression", "new-expression"]), field("argument", "array-expression")).emit(n)

def arm3():
    n = child("punctuator", text = "...")
    return select.ast("new-expression").count(field("arguments"), 1).has(
        field("callee", "identifier", text = ["Map", "Set", "WeakMap", "WeakSet"]),
        field("arguments", "array-expression").no(child("punctuator", text = ",")).count(field("elements"), 1).has(single_elem_arr(n)),
    ).emit(n)

def arm4():
    n = child("punctuator", text = "...")
    arg0 = field("arguments", "array-expression")
    return select.ast("new-expression").has(
        field("callee", "identifier", text = TYPED_ARRAYS),
        arg0.no(child("punctuator", text = ",")).count(field("elements"), 1).has(single_elem_arr(n)),
    ).has(arg0.field_index.is_(0)).emit(n)

def arm5():
    n = child("punctuator", text = "...")
    arg0 = field("arguments", "array-expression")
    return select.ast("call-expression").has(
        field("callee", "member-expression").has(
            field("object", "identifier", text = ["Promise", "Array", "Object"] + TYPED_ARRAYS),
            field("property", "identifier", text = ["fromEntries", "from", "all", "allSettled", "race", "any"]),
        ),
        arg0.no(child("punctuator", text = ",")).count(field("elements"), 1).has(single_elem_arr(n)),
    ).has(arg0.field_index.is_(0)).emit(n)

def arm6():
    n = child("punctuator", text = "...")
    return select.ast("for-of-statement").has(
        field("right", "array-expression").no(child("punctuator", text = ",")).count(field("elements"), 1).has(single_elem_arr(n)),
    ).emit(n)

def arm7():
    n = child("punctuator", text = "...")
    return select.ast("yield-expression").has(
        child("punctuator", text = "*"),
        field("argument", "array-expression").no(child("punctuator", text = ",")).count(field("elements"), 1).has(single_elem_arr(n)),
    ).emit(n)

def arm9():
    n = child("punctuator", text = "...")
    name = field("property", ["literal", "template-literal"])
    return select.ast("spread-element").has(
        n,
        parent("array-expression").count(field("elements"), 1),
        field("argument", "call-expression").has(field("callee", "member-expression").has(name)),
    ).has(name.string_decoded.matches(r"^(map|filter|slice|flat|flatMap|concat|split)$")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arr_single_spread(field("argument", "call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = ARRAY_METHODS))), True),
        arm9(),
        arr_single_spread(field("argument", "new-expression").has(field("callee", "identifier", text = "Array"))),
        arr_single_spread(field("argument", "await-expression").has(field("argument", "call-expression").has(field("callee", "member-expression").has(field("object", "identifier", text = "Promise"), field("property", "identifier", text = ["all", "allSettled"]))))),
        arr_single_spread(field("argument", "conditional-expression").has(field("consequent", "array-expression", through = ("ts-as-expression", "expression")), field("alternate", "array-expression", through = ("ts-as-expression", "expression")))),
        arr_single_spread(field("argument", "conditional-expression").has(field("consequent", "call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = ARRAY_METHODS))), field("alternate", "call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = ["map", "filter", "slice", "concat"]))))),
        arr_single_spread(field("argument", "conditional-expression").has(field("consequent", "await-expression").has(field("argument", "call-expression").has(field("callee", "member-expression").has(field("object", "identifier", text = "Promise"), field("property", "identifier", text = ["all", "allSettled"])))), field("alternate", "call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = ARRAY_METHODS))))),
        arr_single_spread(field("argument", "sequence-expression").has(field("expressions", "call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = ARRAY_METHODS))).last())),
        arr_single_spread(field("argument", "ts-as-expression").has(field("expression", "call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = ARRAY_METHODS))))),
        arr_single_spread(field("argument", "call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = "reduce")), field("arguments", "array-expression").last())),
        obj_single_spread(field("argument", "call-expression").has(field("callee", "member-expression").has(field("object", "identifier", text = "Object"), field("property", "identifier", text = ["fromEntries", "create"])))),
        obj_single_spread(field("argument", "new-expression").has(field("callee", "identifier", text = "Object"))),
        obj_single_spread(field("argument", "conditional-expression").has(field("consequent", "object-expression"), field("alternate", "object-expression"))),
        arr_single_spread(field("argument", "call-expression").has(field("callee", "member-expression").has(field("object", "identifier", text = "Object"), field("property", "identifier", text = ["keys", "values", "entries"])))),
        arr_single_spread(field("argument", "call-expression").has(field("callee", "member-expression").has(field("object", "identifier", text = "Array"), field("property", "identifier", text = ["of", "from"])))),
        obj_single_spread(field("argument", "call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = "reduce")), field("arguments", "object-expression").last()).count(field("arguments"), 2)),
    ],
    suppress = suppress(["no-useless-spread"]),
)
