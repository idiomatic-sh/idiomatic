load("go/revive/revive-directives.star", "suppress")

BUILTIN_IDS = [
    "any",
    "append",
    "bool",
    "byte",
    "cap",
    "clear",
    "close",
    "comparable",
    "complex",
    "complex64",
    "complex128",
    "copy",
    "delete",
    "error",
    "false",
    "float32",
    "float64",
    "imag",
    "int",
    "int8",
    "int16",
    "int32",
    "int64",
    "iota",
    "len",
    "make",
    "max",
    "min",
    "new",
    "nil",
    "panic",
    "print",
    "println",
    "real",
    "recover",
    "rune",
    "string",
    "true",
    "uint",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "uintptr",
]

def arm0():
    id = field("name", "identifier", text = BUILTIN_IDS)
    return select.ast(["var-spec", "const-spec", "function-declaration", "type-parameter-declaration"]).has(id).emit(id)

def arm1():
    id = field("name", "type-identifier", text = BUILTIN_IDS)
    return select.ast(["type-spec", "type-alias"]).has(id).emit(id)

def arm2():
    id = field("name", "identifier", text = BUILTIN_IDS)
    return select.ast(["parameter-declaration", "variadic-parameter-declaration"]).has(id).no(parent("parameter-list").has(parent("method-elem"))).emit(id)

def arm3():
    id = child("identifier", text = BUILTIN_IDS)
    return select.ast(["short-var-declaration", "assignment-statement"]).has(field("left", "expression-list").has(id)).emit(id)

def arm4():
    id = child("identifier", text = BUILTIN_IDS)
    return select.ast("range-clause", tag = "define").has(field("left", "expression-list").has(id)).emit(id)

def arm5():
    id = child("identifier", text = BUILTIN_IDS)
    return select.ast("type-switch-statement").has(field("alias", "expression-list").has(id)).emit(id)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress(["redefines-builtin-id"]),
)
