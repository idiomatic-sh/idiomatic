# instruments-composed-at-edge 0.2.0

Require a call to the plain measurement factory in each unmetered composition.

Accept the factory call through explicit imports, aliases of its ancestor modules, and globs that expose the function or a qualifying module. A glob by itself supplies no call. An explicit import, local function, or local module with the same name takes precedence over a glob. These checks compare bindings within each process root file.
