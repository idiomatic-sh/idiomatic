# global-tool-dependencies 0.1.0

Check the source and destination of each local Cargo dependency declared by a repository-global tool. Report the importing manifest, dependency kind, package identity and resolved manifest. Workspace membership and unused catalog declarations do not create imports.

Tastemaker resolves direct path dependencies, package aliases, workspace-inherited dependencies and registry or Git dependencies patched to local manifests. Every allowed local destination is itself under `tools/`, so its dependencies are checked in turn. Unpatched registry and Git dependencies expose a package name and source kind but no repository manifest or publisher. Establishing their ownership requires source provenance beyond this rule. This is a Cargo dependency check. Paths opened by a build script or a running tool are outside its inputs.
