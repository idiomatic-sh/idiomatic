load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("targets", "name")
    v = field("value", ["list", "dict", "set", "list-comp", "dict-comp", "set-comp"])
    return select.ast("class-def").has(field("body", "assign").has(t, v.first())).has(t.static_name.is_(not_(["__slots__", "__dict__", "__weakref__", "__annotations__"]))).emit(v)

def arm1():
    t = field("target", "name")
    v = field("value", ["list", "dict", "set", "list-comp", "dict-comp", "set-comp"])
    return select.ast("class-def").has(field("body", "ann-assign").has(t, v.first())).has(t.static_name.is_(not_(["__slots__", "__dict__", "__weakref__", "__annotations__"]))).emit(v)

def arm2():
    t = field("targets", "name")
    v = field("value", "call")
    f = field("func", ["name", "attribute"])
    return select.ast("class-def").has(field("body", "assign").has(t, v.has(f).first())).has(t.static_name.is_(not_(["__slots__", "__dict__", "__weakref__", "__annotations__"])), f.qualified_name.is_(["builtins.list", "builtins.dict", "builtins.set", "collections.Counter", "collections.OrderedDict", "collections.defaultdict", "collections.deque"])).emit(v)

def arm3():
    t = field("target", "name")
    v = field("value", "call")
    f = field("func", ["name", "attribute"])
    return select.ast("class-def").has(field("body", "ann-assign").has(t, v.has(f).first())).has(t.static_name.is_(not_(["__slots__", "__dict__", "__weakref__", "__annotations__"])), f.qualified_name.is_(["builtins.list", "builtins.dict", "builtins.set", "collections.Counter", "collections.OrderedDict", "collections.defaultdict", "collections.deque"])).emit(v)

def arm4():
    ann = field("annotation", ["name", "attribute"])
    v = field("value")
    return select.ast("ann-assign").has(ann, v.first()).has(ann.qualified_name.is_(["typing.ClassVar", "typing_extensions.ClassVar", "typing.Final", "typing_extensions.Final", "typing.Sequence", "typing.AbstractSet", "typing.FrozenSet", "typing.Mapping", "typing_extensions.Sequence", "typing_extensions.AbstractSet", "typing_extensions.FrozenSet", "typing_extensions.Mapping", "collections.abc.Sequence", "collections.abc.Set", "collections.abc.Mapping"])).emit(v)

def arm5():
    ann = field("value", ["name", "attribute"])
    v = field("value")
    return select.ast("ann-assign").has(field("annotation", "subscript").has(ann.first()), v.first()).has(ann.qualified_name.is_(["typing.ClassVar", "typing_extensions.ClassVar", "typing.Final", "typing_extensions.Final", "typing.Sequence", "typing.AbstractSet", "typing.FrozenSet", "typing.Mapping", "typing_extensions.Sequence", "typing_extensions.AbstractSet", "typing_extensions.FrozenSet", "typing_extensions.Mapping", "collections.abc.Sequence", "collections.abc.Set", "collections.abc.Mapping"])).emit(v)

def arm6():
    v = field("value")
    return select.ast("class-def").has(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = ["dataclasses.dataclass", "attr.define", "attr.frozen", "attr.mutable", "attrs.define", "attrs.frozen", "attrs.mutable", "attr.s"])), field("body", "ann-assign").has(v.first())).emit(v)

def arm7():
    v = field("value")
    return select.ast("class-def").has(field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = ["dataclasses.dataclass", "attr.define", "attr.frozen", "attr.mutable", "attrs.define", "attrs.frozen", "attrs.mutable", "attr.s"]))), field("body", "ann-assign").has(v.first())).emit(v)

def arm8():
    v = field("value")
    return select.ast("class-def").has(child("call-arguments").has(child(["name", "attribute"], qualified_name = ["typing.TypedDict", "typing_extensions.TypedDict", "typing.NamedTuple", "typing_extensions.NamedTuple", "pydantic.BaseModel", "pydantic.v1.BaseModel", "pydantic.BaseConfig", "pydantic.v1.BaseConfig", "pydantic.generics.GenericModel", "pydantic.v1.generics.GenericModel", "pydantic.BaseSettings", "pydantic.v1.BaseSettings", "pydantic_settings.BaseSettings", "sqlmodel.SQLModel", "msgspec.Struct", "enum.Enum", "enum.IntEnum", "enum.StrEnum", "enum.Flag", "enum.IntFlag"])), field("body", ["assign", "ann-assign"]).has(v.first())).emit(v)

def arm9():
    v = field("value")
    return select.ast("class-def").has(child("call-arguments").has(child("name").has(declaration("class-def", binding_writes = 0).has(parent("module"), child("call-arguments").has(child(["name", "attribute"], qualified_name = ["typing.TypedDict", "typing_extensions.TypedDict", "typing.NamedTuple", "typing_extensions.NamedTuple", "pydantic.BaseModel", "pydantic.v1.BaseModel", "pydantic.BaseConfig", "pydantic.v1.BaseConfig", "pydantic.generics.GenericModel", "pydantic.v1.generics.GenericModel", "pydantic.BaseSettings", "pydantic.v1.BaseSettings", "pydantic_settings.BaseSettings", "sqlmodel.SQLModel", "msgspec.Struct", "enum.Enum", "enum.IntEnum", "enum.StrEnum", "enum.Flag", "enum.IntFlag"]))))), field("body", ["assign", "ann-assign"]).has(v.first())).emit(v)

def arm10():
    v = field("value")
    return select.ast("class-def").has(child("call-arguments").has(child(["name", "attribute"], qualified_name = ["ctypes.Structure", "ctypes.Union", "ctypes.BigEndianStructure", "ctypes.LittleEndianStructure", "ctypes.BigEndianUnion", "ctypes.LittleEndianUnion"])), field("body", "assign").has(field("targets", "name", static_name = "_fields_"), v.first())).emit(v)

def arm11():
    v = field("value")
    return select.ast("class-def").has(child("call-arguments").has(child("name").has(declaration("class-def").has(parent("module"), child("call-arguments").has(child(["name", "attribute"], qualified_name = ["ctypes.Structure", "ctypes.Union", "ctypes.BigEndianStructure", "ctypes.LittleEndianStructure", "ctypes.BigEndianUnion", "ctypes.LittleEndianUnion"]))))), field("body", "assign").has(field("targets", "name", static_name = "_fields_"), v.first())).emit(v)

def arm12():
    a1 = field("body", "ann-assign")
    t1 = field("target", "name")
    a2 = field("body", "assign")
    t2 = field("targets", "name")
    v = field("value")
    return select.ast("class-def").has(a1.has(t1, field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = ["typing.ClassVar", "typing_extensions.ClassVar", "typing.Final", "typing_extensions.Final"]).first())), a2.has(t2, v.first())).has(t1.static_name.is_(t2.static_name), a1.start.is_(lt(a2.start))).emit(v)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    unless = [
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
        arm12(),
    ],
    suppress = suppress(["RUF012"]),
)
