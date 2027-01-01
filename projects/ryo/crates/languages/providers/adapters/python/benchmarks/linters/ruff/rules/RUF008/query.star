load("python/ruff/noqa-directives.star", "suppress")

DC_DECS = [
    "dataclasses.dataclass",
    "attr.define",
    "attr.frozen",
    "attr.mutable",
    "attrs.define",
    "attrs.frozen",
    "attrs.mutable",
    "attr.s",
    "attr.attributes",
    "attr.attrs",
]

def arm0():
    v = field("value", ["list", "dict", "set", "list-comp", "dict-comp", "set-comp"])
    return select.ast("class-def").has(field("decorator-list", "decorator"), contains(["name", "attribute"], outside = ["function-def", "async-function-def", "class-def", "assign", "ann-assign", "aug-assign", "expr", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "match", "raise", "assert", "delete", "import", "import-from"], qualified_name = DC_DECS).has(parent("decorator")), field("body", "ann-assign").has(v.first())).emit(v)

def arm1():
    v = field("value", ["list", "dict", "set", "list-comp", "dict-comp", "set-comp"])
    return select.ast("class-def").has(field("decorator-list", "decorator"), contains("call", outside = ["function-def", "async-function-def", "class-def", "assign", "ann-assign", "aug-assign", "expr", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "match", "raise", "assert", "delete", "import", "import-from"]).has(field("func", ["name", "attribute"], qualified_name = DC_DECS), parent("decorator")), field("body", "ann-assign").has(v.first())).emit(v)

def arm2():
    v = field("value", "call")
    f = field("func", ["name", "attribute"])
    return select.ast("class-def").has(field("decorator-list", "decorator"), contains(["name", "attribute"], outside = ["function-def", "async-function-def", "class-def", "assign", "ann-assign", "aug-assign", "expr", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "match", "raise", "assert", "delete", "import", "import-from"], qualified_name = DC_DECS).has(parent("decorator")), field("body", "ann-assign").has(v.has(f).first())).has(f.qualified_name.is_(["builtins.list", "builtins.dict", "builtins.set", "collections.Counter", "collections.OrderedDict", "collections.defaultdict", "collections.deque"])).emit(v)

def arm3():
    v = field("value", "call")
    f = field("func", ["name", "attribute"])
    return select.ast("class-def").has(field("decorator-list", "decorator"), contains("call", outside = ["function-def", "async-function-def", "class-def", "assign", "ann-assign", "aug-assign", "expr", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "match", "raise", "assert", "delete", "import", "import-from"]).has(field("func", ["name", "attribute"], qualified_name = DC_DECS), parent("decorator")), field("body", "ann-assign").has(v.has(f).first())).has(f.qualified_name.is_(["builtins.list", "builtins.dict", "builtins.set", "collections.Counter", "collections.OrderedDict", "collections.defaultdict", "collections.deque"])).emit(v)

def arm4():
    v = field("value", "call")
    f = field("value", ["name", "attribute"])
    return select.ast("class-def").has(field("decorator-list", "decorator"), contains(["name", "attribute"], outside = ["function-def", "async-function-def", "class-def", "assign", "ann-assign", "aug-assign", "expr", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "match", "raise", "assert", "delete", "import", "import-from"], qualified_name = DC_DECS).has(parent("decorator")), field("body", "ann-assign").has(v.has(field("func", "subscript").has(f.first())).first())).has(f.qualified_name.is_(["builtins.list", "builtins.dict", "builtins.set", "collections.Counter", "collections.OrderedDict", "collections.defaultdict", "collections.deque"])).emit(v)

def arm5():
    v = field("value", "call")
    f = field("value", ["name", "attribute"])
    return select.ast("class-def").has(field("decorator-list", "decorator"), contains("call", outside = ["function-def", "async-function-def", "class-def", "assign", "ann-assign", "aug-assign", "expr", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "match", "raise", "assert", "delete", "import", "import-from"]).has(field("func", ["name", "attribute"], qualified_name = DC_DECS), parent("decorator")), field("body", "ann-assign").has(v.has(field("func", "subscript").has(f.first())).first())).has(f.qualified_name.is_(["builtins.list", "builtins.dict", "builtins.set", "collections.Counter", "collections.OrderedDict", "collections.defaultdict", "collections.deque"])).emit(v)

def arm6():
    v = field("value")
    return select.ast("ann-assign").has(field("annotation", "constant", text = "None"), v.first()).emit(v)

def arm7():
    v = field("value")
    return select.ast("ann-assign").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = ["typing.Union", "typing_extensions.Union"]).first(), field("slice", "tuple").no(field("elts"))), v.first()).emit(v)

def arm8():
    a = field("annotation", "name")
    v = field("value")
    return select.ast("ann-assign").has(a, v.first()).has(a.binding_state.is_("builtin"), a.qualified_name.is_(["builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str"])).emit(v)

def arm9():
    a = field("annotation", ["name", "attribute"])
    v = field("value")
    return select.ast("ann-assign").has(a, v.first()).has(a.qualified_name.is_(["builtins.frozenset", "builtins.tuple", "builtins.frozendict", "typing.ClassVar", "typing_extensions.ClassVar", "collections.abc.Sized", "typing.LiteralString", "typing.Sized", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"])).emit(v)

def arm10():
    a = field("value", ["name", "attribute"])
    v = field("value")
    return select.ast("ann-assign").has(field("annotation", "subscript").has(a.first()), v.first()).has(a.qualified_name.is_(["builtins.frozenset", "builtins.tuple", "builtins.frozendict", "typing.ClassVar", "typing_extensions.ClassVar", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"])).emit(v)

def arm11(branch):
    l = field("left", ["constant", "name", "attribute"])
    r = field("right", ["constant", "name", "attribute"])
    v = field("value")
    base = select.ast("ann-assign").has(field("annotation", "bin-op", tag = "vbar").has(l, r), v.first())
    if branch == 0:
        return base.has(l.text.is_("None"), r.text.is_("None")).emit(v)
    elif branch == 1:
        return base.has(l.text.is_("None"), r.qualified_name.is_(["collections.abc.Sized", "typing.LiteralString", "typing.Sized", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str", "builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"])).emit(v)
    elif branch == 2:
        return base.has(l.qualified_name.is_(["collections.abc.Sized", "typing.LiteralString", "typing.Sized", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str", "builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"]), r.text.is_("None")).emit(v)
    else:
        return base.has(l.qualified_name.is_(["collections.abc.Sized", "typing.LiteralString", "typing.Sized", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str", "builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"]), r.qualified_name.is_(["collections.abc.Sized", "typing.LiteralString", "typing.Sized", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str", "builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"])).emit(v)

def arm12(branch):
    o = field("value", ["name", "attribute"])
    e0 = field("slice", ["constant", "name", "attribute"])
    v = field("value")
    base = select.ast("ann-assign").has(field("annotation", "subscript").has(o.first(), e0), v.first()).has(o.qualified_name.is_(["typing.Optional", "typing_extensions.Optional"]))
    if branch == 0:
        return base.has(e0.text.is_("None")).emit(v)
    else:
        return base.has(e0.qualified_name.is_(["collections.abc.Sized", "typing.LiteralString", "typing.Sized", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str", "builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"])).emit(v)

def arm13():
    o = field("value", ["name", "attribute"])
    e0 = field("value", ["name", "attribute"])
    v = field("value")
    return select.ast("ann-assign").has(field("annotation", "subscript").has(o.first(), field("slice", "subscript").has(e0.first())), v.first()).has(o.qualified_name.is_(["typing.Optional", "typing_extensions.Optional"]), e0.qualified_name.is_(["builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"])).emit(v)

def arm14(branch):
    u = field("value", ["name", "attribute"])
    e0 = field("elts", ["constant", "name", "attribute"])
    e1 = field("elts", ["constant", "name", "attribute"])
    v = field("value")
    base = select.ast("ann-assign").has(field("annotation", "subscript").has(u.first(), field("slice", "tuple").has(e0.first(), e1.last()).count(field("elts"), 2)), v.first()).has(u.qualified_name.is_(["typing.Union", "typing_extensions.Union"]), e0.field_index.is_(0), e1.field_index.is_(1))
    if branch == 0:
        return base.has(e0.text.is_("None"), e1.text.is_("None")).emit(v)
    elif branch == 1:
        return base.has(e0.text.is_("None"), e1.qualified_name.is_(["collections.abc.Sized", "typing.LiteralString", "typing.Sized", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str", "builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"])).emit(v)
    elif branch == 2:
        return base.has(e0.qualified_name.is_(["collections.abc.Sized", "typing.LiteralString", "typing.Sized", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str", "builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"]), e1.text.is_("None")).emit(v)
    else:
        return base.has(e0.qualified_name.is_(["collections.abc.Sized", "typing.LiteralString", "typing.Sized", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str", "builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"]), e1.qualified_name.is_(["collections.abc.Sized", "typing.LiteralString", "typing.Sized", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str", "builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"])).emit(v)

def arm15(branch):
    ann = field("value", ["name", "attribute"])
    e0 = field("elts", ["constant", "name", "attribute"])
    v = field("value")
    base = select.ast("ann-assign").has(field("annotation", "subscript").has(ann.first(), field("slice", "tuple").has(e0)), v.first()).has(ann.qualified_name.is_(["typing.Annotated", "typing_extensions.Annotated"]), e0.field_index.is_(0))
    if branch == 0:
        return base.has(e0.text.is_("None")).emit(v)
    else:
        return base.has(e0.qualified_name.is_(["collections.abc.Sized", "typing.LiteralString", "typing.Sized", "builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.object", "builtins.range", "builtins.str", "builtins.frozenset", "builtins.tuple", "builtins.frozendict", "collections.abc.ByteString", "collections.abc.Collection", "collections.abc.Container", "collections.abc.Iterable", "collections.abc.Mapping", "collections.abc.Reversible", "collections.abc.Sequence", "collections.abc.Set", "typing.AbstractSet", "typing.ByteString", "typing.Callable", "typing.Collection", "typing.Container", "typing.FrozenSet", "typing.Iterable", "typing.Literal", "typing.Mapping", "typing.Never", "typing.NoReturn", "typing.Reversible", "typing.Sequence", "typing.Tuple"])).emit(v)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    unless = [arm6(), arm7(), arm8(), arm9(), arm10()] + [arm11(branch) for branch in range(4)] + [arm12(branch) for branch in range(2)] + [arm13()] + [arm14(branch) for branch in range(4)] + [arm15(branch) for branch in range(2)],
    suppress = suppress(["RUF008"]),
)
