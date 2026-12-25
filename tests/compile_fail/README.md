# Compile-fail diagnostic tests

Each `<name>.tetra` file must be rejected by `Tetra check` (nonzero exit) and
must not panic the compiler. The matching `<name>.expect` sidecar lists required
substrings from the diagnostic output, one per line; blank lines and lines
starting with `#` are ignored.

Run them with:

```bash
TETRA_BIN=target/release/Tetra bash tests/negative_validation.sh
```

The suite is also invoked by `scripts/release_check.sh` and CI.
