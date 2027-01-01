load("python/ruff/noqa-directives.star", "suppress")

ENUM_BASES = [
    "enum.Enum", "enum.Flag", "enum.IntEnum", "enum.IntFlag",
    "enum.StrEnum", "enum.ReprEnum", "enum.CheckEnum",
]
CACHE_DECS = ["functools.cache", "functools.lru_cache"]
STATIC_OR_CLASS_DECS = [
    "builtins.staticmethod", "builtins.classmethod",
    "abc.abstractstaticmethod", "abc.abstractclassmethod",
]
FN_KINDS = ["function-def", "async-function-def"]

def enum_leaf(is_sub):
    if is_sub:
        return child("subscript").has(field("value", ["name", "attribute"], qualified_name = ENUM_BASES).first())
    return child(["name", "attribute"], qualified_name = ENUM_BASES)

def enum_chain(depth, is_sub):
    inner = child("call-arguments").has(enum_leaf(is_sub))
    for _i in range(depth):
        ref = child("name", through = ("subscript", "value"))
        inner = child("call-arguments").has(
            ref.has(declaration("class-def").has(inner)).no(declaration("class-def", scope_id = ref.scope_id, start = gt(ref.start))),
        )
    return inner

def arm0():
    d = field("decorator-list", "decorator")
    f = child("name")
    return select.ast(FN_KINDS).has(d.has(f), nearest("class-def", outside = FN_KINDS + ["lambda"]), field("name", "identifier", text = not_(["__new__", "__init_subclass__", "__class_getitem__"]))).has(f.qualified_name.is_(CACHE_DECS)).emit(d)

def arm1():
    d = field("decorator-list", "decorator")
    f = child("attribute")
    return select.ast(FN_KINDS).has(d.has(f), nearest("class-def", outside = FN_KINDS + ["lambda"]), field("name", "identifier", text = not_(["__new__", "__init_subclass__", "__class_getitem__"]))).has(f.qualified_name.is_(CACHE_DECS)).emit(d)

def arm2():
    d = field("decorator-list", "decorator")
    f = field("func", ["name", "attribute"])
    return select.ast(FN_KINDS).has(d.has(child("call").has(f)), nearest("class-def", outside = FN_KINDS + ["lambda"]), field("name", "identifier", text = not_(["__new__", "__init_subclass__", "__class_getitem__"]))).has(f.qualified_name.is_(CACHE_DECS)).emit(d)

def unless_static_or_class(dec_inner):
    d = field("decorator-list", "decorator")
    return select.ast(FN_KINDS).has(
        d,
        field("decorator-list", "decorator").has(dec_inner).first(),
    ).emit(d)

def unless_enum_class(base_check):
    d = field("decorator-list", "decorator")
    return select.ast("class-def").has(
        base_check.first(),
        contains(FN_KINDS, outside = "class-def").has(d),
    ).emit(d)

def unless_attr_enum(via_sub_cls, is_sub):
    aname = field("attr", "identifier")
    inner_cls = field("body", "class-def")
    d = field("decorator-list", "decorator")
    attr_check = child("attribute", through = ("subscript", "value")).has(
        aname,
        field("value", "name").has(
            declaration("class-def").has(
                inner_cls.has(
                    child("call-arguments").has(enum_leaf(is_sub)),
                    field("name", "identifier", text = aname.text),
                ),
            ).no(
                field("body", "assign", start = gt(inner_cls.start)).has(field("targets", "name", static_name = aname.text)),
                field("body", "delete", start = gt(inner_cls.start)).has(field("targets", "name", static_name = aname.text)),
            ),
        ).first(),
    )
    if via_sub_cls:
        base_check = child("call-arguments").has(child("name", through = ("subscript", "value")).has(declaration("class-def").has(child("call-arguments").has(attr_check))))
    else:
        base_check = child("call-arguments").has(attr_check)
    return select.ast("class-def").has(
        base_check.first(),
        contains(FN_KINDS, outside = "class-def").has(d),
    ).emit(d)

def unless_deep_attr_enum(is_sub):
    aname = field("attr", "identifier")
    ai = field("attr", "identifier")
    am = field("attr", "identifier")
    d = field("decorator-list", "decorator")
    base_check = child("call-arguments").has(
        child("attribute", through = ("subscript", "value")).has(
            aname,
            field("value", "attribute").has(
                ai,
                field("value", "attribute").has(
                    am,
                    field("value", "name").has(
                        declaration("class-def").has(
                            field("body", "class-def").has(
                                field("name", "identifier", text = am.text),
                                field("body", "class-def").has(
                                    field("name", "identifier", text = ai.text),
                                    field("body", "class-def").has(
                                        child("call-arguments").has(enum_leaf(is_sub)),
                                        field("name", "identifier", text = aname.text),
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    )
    return select.ast("class-def").has(
        base_check.first(),
        contains(FN_KINDS, outside = "class-def").has(d),
    ).emit(d)

QUERY = query(
    [arm0(), arm1(), arm2()],
    unless = (
        [
            unless_static_or_class(child(["name", "attribute"], qualified_name = STATIC_OR_CLASS_DECS)),
            unless_static_or_class(child("call").has(field("func", ["name", "attribute"], qualified_name = STATIC_OR_CLASS_DECS))),
        ]
        + [unless_enum_class(enum_chain(depth, is_sub)) for depth in range(6) for is_sub in [False, True]]
        + [unless_attr_enum(via_sub, is_sub) for via_sub in [False, True] for is_sub in [False, True]]
        + [unless_deep_attr_enum(False), unless_deep_attr_enum(True)]
    ),
    suppress = suppress(["B019"]),
)
