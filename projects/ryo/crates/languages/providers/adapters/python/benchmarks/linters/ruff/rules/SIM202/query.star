load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    u = field("test", "unary-op", tag = "name-token")
    return select.ast("if").has(field("body", "raise"), u.has(field("operand", "compare", tag = "notequal").count(field("comparators"), 1))).count(field("body"), 1).emit(u)

def arm1():
    u = contains("unary-op", tag = "name-token")
    return select.ast("if").has(field("body", "raise"), field("test").has(u.has(field("operand", "compare", tag = "notequal").count(field("comparators"), 1)))).count(field("body"), 1).emit(u)

def arm2():
    fn = select.ast(["function-def", "async-function-def"])
    u = contains("unary-op", outside = ["function-def", "async-function-def", "class-def", "lambda", "list-comp", "set-comp", "dict-comp", "generator-exp"], tag = "name-token")
    return fn.has(field("body", not_(["function-def", "async-function-def", "class-def"])).has(u.has(field("operand", "compare", tag = "notequal").count(field("comparators"), 1)))).has(fn.static_name.is_(["__eq__", "__ne__", "__lt__", "__le__", "__gt__", "__ge__"])).emit(u)

QUERY = query(
    select.ast("unary-op", tag = "name-token").has(field("operand", "compare", tag = "notequal").count(field("comparators"), 1)),
    unless = [
        arm0(),
        arm1(),
        select.ast("unary-op", tag = "name-token").has(field("operand", "compare", tag = "notequal").count(field("comparators"), 1), parent("elif-else-clause").has(parent("if").has(field("body", "raise")).count(field("body"), 1))),
        select.ast("unary-op", tag = "name-token").has(field("operand", "compare", tag = "notequal").count(field("comparators"), 1), ancestor("elif-else-clause", outside = ["expr", "return", "assign", "aug-assign", "ann-assign", "if", "for", "async-for", "while", "with", "async-with", "try", "raise", "assert", "delete", "match", "function-def", "async-function-def", "class-def"]).has(parent("if").has(field("body", "raise")).count(field("body"), 1))),
        arm2(),
    ],
    suppress = suppress(["SIM202"]),
)
