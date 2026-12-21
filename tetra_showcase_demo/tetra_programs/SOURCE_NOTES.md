# Tetra Source Notes (read-only inspection)

Tetra binary accepts no CLI flags in current build; it runs built-in geometric algebra demos on startup.
.tetra source files exist in the repo but the released binary does not yet expose a `run <file>` subcommand.
All demo programs are therefore captured via the binary's default stdout.

Proven features from inspection:
- Geometric product (e1*e2 etc.)
- Reverse operation
- Scalar + multivector output

Limitations:
- No user .tetra file execution exposed in this binary release.
- Phase/fold CLI not yet wired.