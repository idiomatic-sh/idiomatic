def arm0():
    n = child("ident", matches = r"^_[A-Za-z0-9]")
    return select.glob(["src/**", "**/src/**"]).ast("name").has(n).emit(n)

def arm1():
    w = child("wildcard-pat")
    return select.glob(["src/**", "**/src/**"]).ast("let-stmt").has(w).emit(w)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
