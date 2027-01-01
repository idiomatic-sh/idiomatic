load("bash/shellcheck/shellcheck-directives.star", "suppress")

SYSTEM_DIRS = [
    "/",
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/home",
    "/lib",
    "/lib64",
    "/mnt",
    "/opt",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/srv",
    "/sys",
    "/tmp",
    "/usr",
    "/var",
]

def arm0():
    flag = field("argument", "word")
    v_dir = field("argument", "word", static_name = SYSTEM_DIRS)
    return select.ast("command").has(field("name", "command-name").has(child("word", static_name = "rm")), flag.has(flag.static_name.matches(r"^-[A-Za-z]*[rR]")), v_dir).emit(v_dir)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2114"]),
)
