load("python/ruff/noqa-directives.star", "suppress")

PATH_QNS = ["pathlib.Path", "pathlib.PurePath", "pathlib.PosixPath", "pathlib.WindowsPath", "pathlib.PurePosixPath", "pathlib.PureWindowsPath"]

def bad_suffix(base, arg, branch):
    if branch == 0:
        return base.has(arg.string_decoded.starts_with(not_(".")))
    elif branch == 1:
        return base.has(arg.string_decoded.is_("."))
    elif branch == 2:
        return base.has(arg.string_decoded.ends_with("."))
    return base.has(arg.string_decoded.matches(r"^\\.+$"))

def path_call():
    return field("value", "call").has(field("func", ["name", "attribute"], qualified_name = PATH_QNS))

def path_var_assign():
    return field("value", "name").has(declaration("name").has(parent("assign").has(path_call())))

def path_var_arg():
    return field("value", "name").has(declaration("arg").has(field("annotation", ["name", "attribute"], qualified_name = PATH_QNS)))

def path_var_ann():
    return field("value", "name").has(declaration("name").has(parent("ann-assign").has(field("annotation", ["name", "attribute"], qualified_name = PATH_QNS))))

def pos_arm(recv, strict, branch):
    arg = child("constant")
    arg_b = arg.has(child(["string-part", "bytes-part"])).no(before(not_("keyword"))) if strict else arg.has(child(["string-part", "bytes-part"]))
    args_b = child("call-arguments").has(arg_b).no(child("keyword")) if strict else child("call-arguments").has(arg_b)
    base = select.ast("call").has(
        field("func", "attribute").has(recv, field("attr", "identifier", text = "with_suffix")),
        args_b,
    ).has(arg.field_index.is_(0), arg.string_decoded.is_(not_("")))
    return bad_suffix(base, arg, branch)

def kw_arm(recv, strict, branch):
    arg = field("value", "constant")
    kw = child("keyword").has(field("arg", "identifier", text = "suffix"), arg.has(child(["string-part", "bytes-part"])))
    if strict:
        args_b = child("call-arguments").has(kw.no(before(), after())).no(child(not_("keyword")))
    else:
        args_b = child("call-arguments").has(kw)
    base = select.ast("call").has(
        field("func", "attribute").has(recv, field("attr", "identifier", text = "with_suffix")),
        args_b,
    ).has(arg.string_decoded.is_(not_("")))
    return bad_suffix(base, arg, branch)

QUERY = query(
    [pos_arm(path_call(), True, b) for b in range(4)]
    + [kw_arm(path_call(), True, b) for b in range(4)]
    + [pos_arm(path_var_assign(), False, b) for b in range(4)]
    + [kw_arm(path_var_assign(), False, b) for b in range(4)]
    + [pos_arm(path_var_arg(), False, b) for b in range(4)]
    + [pos_arm(path_var_ann(), False, b) for b in range(4)],
    suppress = suppress(["PTH210"]),
)
