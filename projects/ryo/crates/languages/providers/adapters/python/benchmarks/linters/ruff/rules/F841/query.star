load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
FN_LAMBDA = ["function-def", "async-function-def", "lambda"]
FN_CLS = ["function-def", "async-function-def", "class-def"]
IGNORED_RE = r"^(?:_+|_+[a-zA-Z0-9_]*[a-zA-Z0-9]+)$"
SPECIAL_NAMES = ["__tracebackhide__", "__traceback_info__", "__traceback_supplement__", "__debuggerskip__"]
PYI_BUILTINS = [
    "type", "object", "int", "str", "float", "bool", "bytes", "list", "dict", "set",
    "tuple", "frozenset", "complex", "bytearray", "memoryview", "range", "slice",
    "super", "property", "classmethod", "staticmethod", "Exception", "BaseException",
    "ValueError", "TypeError",
]

def arm0():
    t = field("targets", "name", binding_reads = 0, binding_depth = gt(0), binding_kind = "variable", static_name = not_(SPECIAL_NAMES))
    return select.ast("assign").has(t, ancestor(FN_LAMBDA, outside = "class-def")).has(t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm1():
    t = field("target", "name", binding_reads = 0, binding_depth = gt(0), binding_kind = "variable", static_name = not_(SPECIAL_NAMES))
    return select.ast("ann-assign").has(t, field("value"), ancestor(FN_LAMBDA, outside = "class-def")).has(t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm2():
    t = field("target", "name", binding_reads = 0, binding_depth = gt(0), binding_kind = "variable", static_name = not_(SPECIAL_NAMES))
    return select.ast("named-expr").has(t, ancestor(FN_LAMBDA, outside = "class-def")).no(ancestor("arg")).has(t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm3():
    t = field("optional-vars", "name", binding_reads = 0, binding_depth = gt(0), binding_kind = "variable", static_name = not_(SPECIAL_NAMES))
    return select.ast("withitem").has(t, ancestor(FN_LAMBDA, outside = "class-def")).has(t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm4():
    t = contains("name", binding_reads = 0, binding_depth = gt(0), binding_kind = "variable", static_name = not_(SPECIAL_NAMES))
    return select.ast("assign").has(field("targets", ["tuple", "list"]).has(t), field("value", ["tuple", "list"]), ancestor(FN_LAMBDA, outside = "class-def")).has(t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm5():
    t = contains("name", binding_reads = 0, binding_depth = gt(0), binding_kind = "variable", static_name = not_(SPECIAL_NAMES))
    return select.ast("withitem").has(field("optional-vars", "list").has(t), ancestor(FN_LAMBDA, outside = "class-def")).has(t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm6():
    t = field("name", "identifier", starts_with = not_("_"), binding_reads = 0, binding_depth = gt(0), binding_kind = "exception")
    return select.ast("except-handler").has(t, ancestor(FN_LAMBDA, outside = "class-def")).emit(t)

def arm7():
    t = field("name", "identifier", starts_with = not_("_"), binding_reads = 0, binding_depth = 0, binding_kind = "exception")
    return select.ast("except-handler").has(t).no(ancestor(["function-def", "async-function-def", "class-def", "lambda"])).emit(t)

def arm8():
    t = field("name", "identifier", starts_with = not_("_"))
    return select.ast("except-handler").has(t).no(field("body").has(contains("name", static_name = t.text))).emit(t)

def arm9():
    t = select.ast("name", binding_depth = gt(0), binding_kind = "variable", binding_access = ["declaration", "write"])
    ref = contains("name", outside = FN_CLS, binding_id = t.binding_id, end = lt(t.start))
    return t.has(
        shadowed("name").has(parent("assign").has(parent("module"))),
        parent("assign"),
        t.static_name.matches(not_(IGNORED_RE)),
        nearest(FN_KINDS, outside = "class-def").has(
            ref.has(ancestor("constant").has(ancestor("ann-assign").has(field("annotation")))),
        ),
        nearest(FN_KINDS, outside = "class-def").no(
            contains("name", binding_id = t.binding_id, binding_access = ["read", "read-write"]).no(
                ancestor("constant").has(ancestor("ann-assign").has(field("annotation"))),
            ),
        ),
    )

def arm13():
    t = field("targets", "name", binding_depth = gt(0), binding_kind = "variable")
    return select.ast("module").has(
        field("body", "import-from").has(field("names", "alias").has(field("name", "identifier", text = "annotations"))).first(),
        field("body", "assign").has(field("targets", "name")).first(),
        contains("assign").has(
            t.has(
                shadowed("name").has(parent("assign").has(parent("module"))),
            ),
            nearest(FN_KINDS, outside = "class-def").no(
                contains("name", binding_id = t.binding_id, binding_access = ["read", "read-write"]).no(
                    ancestor("ann-assign").has(field("annotation")),
                    ancestor("arg").has(field("annotation")),
                    ancestor(FN_KINDS).has(field("returns")),
                ),
            ),
        ),
        t.static_name.matches(not_(IGNORED_RE)),
    ).emit(t)

def arm14():
    t = select.glob("**", path_suffixes = ".pyi").ast("name", binding_depth = gt(0), binding_kind = "variable", static_name = PYI_BUILTINS)
    return t.has(
        parent("assign"),
        nearest(FN_KINDS, outside = "class-def").no(
            contains("name", binding_id = t.binding_id, binding_access = ["read", "read-write"]).no(
                ancestor("ann-assign").has(field("annotation")),
                ancestor("arg").has(field("annotation")),
                ancestor(FN_KINDS).has(field("returns")),
            ),
        ),
    ).no(
        ancestor("module").has(field("body", "delete").has(field("targets", "name", static_name = t.static_name))),
    )

def arm15():
    nl_id = field("names", "identifier", binding_state = not_("unbound"))
    t = contains("name", outside = FN_KINDS, static_name = nl_id.static_name)
    return select.ast("nonlocal").has(
        nl_id.has(parent("nonlocal").has(nearest(FN_KINDS).has(t))),
    ).emit(t)

def arm16():
    t = contains("name", outside = FN_KINDS, binding_reads = 0)
    return select.ast("call").has(
        field("func", "name", static_name = "locals").first(),
        nearest(FN_KINDS).has(t),
    ).emit(t)

def arm17(branch):
    t = select.ast("name", binding_reads = 0)
    fn = nearest(FN_KINDS)
    base = t.has(fn)
    if branch == 0:
        return base.has(t.binding_id.is_(lt(fn.start)))
    return base.has(t.binding_id.is_(ge(fn.end)))

def arm18():
    t1 = select.ast("name", binding_reads = 0, binding_depth = gt(0), binding_kind = "variable", binding_access = ["declaration", "write"])
    t2 = contains("name", outside = FN_KINDS, binding_id = t1.binding_id, binding_access = "write", start = gt(t1.start))
    return t1.has(
        nearest(FN_KINDS).has(
            t2.no(parent("ann-assign").no(field("value"))),
        ),
    )

def arm19():
    t = select.ast("name", binding_reads = 0, binding_depth = gt(0), binding_kind = "variable", binding_access = ["declaration", "write"])
    t0 = contains("name", outside = FN_KINDS, binding_id = t.binding_id, binding_reads = gt(0), end = lt(t.start))
    return t.has(
        nearest(FN_KINDS).has(t0),
        nearest(FN_KINDS).no(
            contains("name", outside = FN_KINDS, binding_id = t.binding_id).has(parent("delete")),
        ),
    )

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
        arm8(),
        arm9(),
        arm13(),
        arm14(),
    ],
    unless = [arm15(), arm16()] + [arm17(branch) for branch in range(2)] + [arm18(), arm19()],
    suppress = suppress(["F841"]),
)
