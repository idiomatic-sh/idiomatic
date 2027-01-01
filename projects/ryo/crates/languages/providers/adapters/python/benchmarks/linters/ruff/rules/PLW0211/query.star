load("python/ruff/noqa-directives.star", "suppress")

STATIC_DECS = ["builtins.staticmethod", "abc.abstractstaticmethod"]
FN_KINDS = ["function-def", "async-function-def"]

def static_fn(is_call, fn_branch):
    if is_call:
        return select.ast("call").has(
            field("func", ["name", "attribute"], qualified_name = STATIC_DECS).first(),
            parent("decorator").has(
                parent(FN_KINDS, static_name = not_("__new__")).has(
                    parent("class-def"),
                    fn_branch,
                ),
            ),
        )
    return select.ast(["name", "attribute"], qualified_name = STATIC_DECS).has(
        parent("decorator").has(
            parent(FN_KINDS, static_name = not_("__new__")).has(
                parent("class-def"),
                fn_branch,
            ),
        ),
    )

def arm_posonly(is_call):
    p = field("posonlyargs", "arg", static_name = ["self", "cls"])
    return static_fn(is_call, field("args", "arguments").has(p.first())).has(p.field_index.is_(0)).emit(p)

def arm_args(is_call):
    p = field("args", "arg", static_name = ["self", "cls"])
    return static_fn(
        is_call,
        field("args", "arguments").has(p.first()).no(field("posonlyargs"), field("posonlyargs", "parameter-with-default")),
    ).has(p.field_index.is_(0)).emit(p)

def arm_pwd(is_call):
    p = contains("arg", static_name = ["self", "cls"])
    return static_fn(
        is_call,
        field("args", "arguments").has(p.has(parent("parameter-with-default").no(after("arg"), after("parameter-with-default"), after("star")))),
    ).emit(p)

def arm6():
    p = field("posonlyargs", "arg", static_name = "self")
    return select.ast(FN_KINDS, static_name = "__new__").has(
        parent("class-def"),
        field("args", "arguments").has(p.first()),
    ).has(p.field_index.is_(0)).emit(p)

def arm7():
    p = field("args", "arg", static_name = "self")
    return select.ast(FN_KINDS, static_name = "__new__").has(
        parent("class-def"),
        field("args", "arguments").has(p.first()).no(field("posonlyargs"), field("posonlyargs", "parameter-with-default")),
    ).has(p.field_index.is_(0)).emit(p)

def arm8():
    p = contains("arg", static_name = "self")
    return select.ast(FN_KINDS, static_name = "__new__").has(
        parent("class-def"),
        field("args", "arguments").has(p.has(parent("parameter-with-default").no(after("arg"), after("parameter-with-default"), after("star")))),
    ).emit(p)

def arm9():
    p = contains("arg", static_name = "self")
    return select.ast(FN_KINDS, static_name = "__new__").has(
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = ["builtins.classmethod", "abc.abstractclassmethod"])).first(),
        field("args", "arguments").has(p),
    ).no(
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = STATIC_DECS)),
        field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = STATIC_DECS).first())),
    ).emit(p)

QUERY = query(
    [arm_posonly(c) for c in [False, True]]
    + [arm_args(c) for c in [False, True]]
    + [arm_pwd(c) for c in [False, True]]
    + [arm6(), arm7(), arm8()],
    unless = arm9(),
    suppress = suppress(["PLW0211"]),
)
