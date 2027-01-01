load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("iter", "call")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.open", "io.open", "io.open_code", "os.fdopen", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO"])))).no(contains("*", outside = "call").has(parent("call-arguments")))).emit(c)

def arm1():
    c = field("iter", "call")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "call").has(field("func", "attribute").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["pathlib.Path", "pathlib.PosixPath", "pathlib.WindowsPath"])), field("attr", "identifier", text = "open"))))).no(contains("*", outside = "call").has(parent("call-arguments")))).emit(c)

def arm2():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(parent("withitem").has(parent("with"), field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.open", "io.open", "io.open_code", "os.fdopen", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO"]))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs.start.is_(lt(recv.start))).emit(c)

def arm3():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(parent("withitem").has(parent("with"), field("context-expr", "call").has(field("func", "attribute").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["pathlib.Path", "pathlib.PosixPath", "pathlib.WindowsPath"])), field("attr", "identifier", text = "open")))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs.start.is_(lt(recv.start))).emit(c)

def arm4():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(parent("assign").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.open", "io.open", "io.open_code", "os.fdopen", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO"]))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs.start.is_(lt(recv.start))).emit(c)

def arm5():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    if_st = ancestor("if")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(parent("assign").has(if_st.has(contains("assign").has(field("targets", "name", static_name = lhs.static_name)).no(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.open", "io.open", "io.open_code", "os.fdopen", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO"])), field("value", "call").has(field("func", "attribute").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["pathlib.Path", "pathlib.PosixPath", "pathlib.WindowsPath"])), field("attr", "identifier", text = "open")))))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(if_st.end.is_(lt(recv.start))).emit(c)

def arm6():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(parent("assign").has(field("value", "call").has(field("func", "attribute").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["pathlib.Path", "pathlib.PosixPath", "pathlib.WindowsPath"])), field("attr", "identifier", text = "open")))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs.binding_writes.is_(0), lhs.binding_state.is_("unique-declaration"), lhs.start.is_(lt(recv.start))).emit(c)

def arm7():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(parent(["tuple", "list"]).has(parent("assign").has(field("value", ["tuple", "list"]).has(field("elts", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.open", "io.open", "io.open_code", "os.fdopen", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO"]))))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs.start.is_(lt(recv.start))).emit(c)

def arm8():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    inner_t = parent(["tuple", "list"])
    inner_v = field("elts", ["tuple", "list"])
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(inner_t.has(parent(["tuple", "list"]).has(parent("assign").has(field("value", ["tuple", "list"]).has(inner_v.has(field("elts", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.open", "io.open", "io.open_code", "os.fdopen", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO"]))))))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(inner_t.field_index.is_(inner_v.field_index), lhs.start.is_(lt(recv.start))).emit(c)

def arm9():
    c = field("iter", "call")
    p = declaration("arg")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "name").has(p.has(field("annotation", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"]))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(p.binding_writes.is_(0)).emit(c)

def arm10():
    c = field("iter", "call")
    p = declaration("arg")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "name").has(p.has(field("annotation", "constant").has(child(["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"])))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(p.binding_writes.is_(0)).emit(c)

def arm11():
    c = field("iter", "call")
    p = declaration("arg")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "name").has(p.has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"])))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(p.binding_writes.is_(0)).emit(c)

def arm12():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(parent("ann-assign").has(field("annotation", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"])))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs.binding_writes.is_(0), lhs.start.is_(lt(recv.start))).emit(c)

def arm13():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(parent("ann-assign").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"]))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs.binding_writes.is_(0), lhs.start.is_(lt(recv.start))).emit(c)

def arm14():
    c = field("iter", "call")
    f = field("func", "name")
    fn = declaration("function-def")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "call").has(f.has(fn.has(field("returns", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"])))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(f.binding_writes.is_(0), fn.start.is_(lt(f.start))).emit(c)

def arm15():
    c = field("iter", "call")
    f = field("func", "name")
    fn = declaration("function-def")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "call").has(f.has(fn.has(field("returns", "subscript").has(field("value", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"]))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(f.binding_writes.is_(0), fn.start.is_(lt(f.start))).emit(c)

def arm16():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    f = field("func", "name")
    fn = declaration("function-def")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(parent("assign").has(field("value", "call").has(f.has(fn.has(field("returns", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"]))))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs.binding_writes.is_(0), lhs.binding_state.is_("unique-declaration"), lhs.start.is_(lt(recv.start)), fn.start.is_(lt(f.start))).emit(c)

def arm17():
    c = field("iter", "call")
    recv = field("value", "name")
    lhs = declaration("name")
    f = field("func", "name")
    fn = declaration("function-def")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(recv.has(lhs.has(parent("assign").has(field("value", "call").has(f.has(fn.has(field("returns", "subscript").has(field("value", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"])))))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs.binding_writes.is_(0), lhs.binding_state.is_("unique-declaration"), lhs.start.is_(lt(recv.start)), fn.start.is_(lt(f.start))).emit(c)

def arm18():
    c = field("iter", "call")
    a1 = field("func", "name")
    lhs1 = declaration("name")
    f = field("value", "name")
    fn = declaration("function-def")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "call").has(a1.has(lhs1.has(parent("assign").has(f.has(fn.has(field("returns", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"]))))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs1.binding_writes.is_(0), lhs1.binding_state.is_("unique-declaration"), fn.start.is_(lt(f.start)), lhs1.start.is_(lt(a1.start))).emit(c)

def arm19():
    c = field("iter", "call")
    a1 = field("func", "name")
    lhs1 = declaration("name")
    f = field("value", "name")
    fn = declaration("function-def")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "call").has(a1.has(lhs1.has(parent("assign").has(f.has(fn.has(field("returns", "subscript").has(field("value", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"])))))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs1.binding_writes.is_(0), lhs1.binding_state.is_("unique-declaration"), fn.start.is_(lt(f.start)), lhs1.start.is_(lt(a1.start))).emit(c)

def arm20():
    c = field("iter", "call")
    a2 = field("func", "name")
    lhs2 = declaration("name")
    a1 = field("value", "name")
    lhs1 = declaration("name")
    f = field("value", "name")
    fn = declaration("function-def")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "call").has(a2.has(lhs2.has(parent("assign").has(a1.has(lhs1.has(parent("assign").has(f.has(fn.has(field("returns", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"])))))))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs2.binding_writes.is_(0), lhs2.binding_state.is_("unique-declaration"), lhs1.binding_writes.is_(0), lhs1.binding_state.is_("unique-declaration"), fn.start.is_(lt(f.start)), lhs1.start.is_(lt(a1.start)), lhs2.start.is_(lt(a2.start))).emit(c)

def arm21():
    c = field("iter", "call")
    a2 = field("func", "name")
    lhs2 = declaration("name")
    a1 = field("value", "name")
    lhs1 = declaration("name")
    f = field("value", "name")
    fn = declaration("function-def")
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("func", "attribute").has(field("attr", "identifier", text = "readlines")), field("func", "attribute").has(field("value", "call").has(a2.has(lhs2.has(parent("assign").has(a1.has(lhs1.has(parent("assign").has(f.has(fn.has(field("returns", "subscript").has(field("value", ["name", "attribute"], qualified_name = ["typing.IO", "typing.BinaryIO", "typing.TextIO", "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO", "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO"]))))))))))))).no(contains("*", outside = "call").has(parent("call-arguments")))).has(lhs2.binding_writes.is_(0), lhs2.binding_state.is_("unique-declaration"), lhs1.binding_writes.is_(0), lhs1.binding_state.is_("unique-declaration"), fn.start.is_(lt(f.start)), lhs1.start.is_(lt(a1.start)), lhs2.start.is_(lt(a2.start))).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
        arm12(),
        arm13(),
        arm14(),
        arm15(),
        arm16(),
        arm17(),
        arm18(),
        arm19(),
        arm20(),
        arm21(),
    ],
    unless = arm5(),
    suppress = suppress(["FURB129"]),
)
