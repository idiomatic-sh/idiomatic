load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = select.glob("**", path_matches = [r"\.pyi?$", not_(r"(?:^|/)__(?:init|main)__\.pyi?$"), not_(r"(?:^|/)[a-z_][a-z0-9_]*\.pyi?$"), not_(r"(?:^|/)(?:setUp|tearDown|setUpClass|tearDownClass|setUpModule|tearDownModule|asyncSetUp|asyncTearDown|setUpTestData|failureException|longMessage|maxDiff)\.pyi?$")]).contents(capture = r"^()")
    return f.has(f.file_module.is_(not_("")), f.file_module.matches(not_(r"(?:^|\.)(?:migrations|versions)\.[a-z0-9_]+$")))

def arm1():
    f = select.glob("**", path_matches = r"(?:^|/)(?:False|None|True|and|as|assert|async|await|break|class|continue|def|del|elif|else|except|finally|for|from|global|if|import|in|is|lambda|nonlocal|not|or|pass|raise|return|try|while|with|yield)\.pyi?$").contents(capture = r"^()")
    return f.has(f.file_module.is_(not_("")))

def arm2():
    f = select.glob("**", path_matches = r"(?:^|/)__(?:init|main)__\.pyi?$").contents(capture = r"^()")
    return f.has(f.file_module.is_(not_("")), f.file_module.matches(not_(r"^[a-z_][a-z0-9_]*\.")))

def arm3():
    f = select.glob("**", path_matches = r"(?:^|/)__(?:init|main)__\.pyi?$").contents(capture = r"^()")
    return f.has(f.file_module.matches(r"^(?:False|None|True|and|as|assert|async|await|break|class|continue|def|del|elif|else|except|finally|for|from|global|if|import|in|is|lambda|nonlocal|not|or|pass|raise|return|try|while|with|yield)\."))

def arm4():
    f = select.glob("**", path_matches = r"^__(?:init|main)__\.pyi?$").contents(capture = r"^()")
    return f.has(f.file_module.matches(r"\..*\."))

def arm5():
    f = select.glob("**", path_matches = r"^[^/]*\.[^/]*/.*__(?:init|main)__\.pyi?$").contents(capture = r"^()")
    return f.has(f.file_module.matches(r"\..*\."))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress(["N999"]),
)
