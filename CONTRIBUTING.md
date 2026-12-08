# Contributing

Thank you for helping. This project builds an operating system, so changes are
reviewed for correctness, not only for style.

## Before you start

- Read `docs/architecture/overview.md` and the decisions in
  `docs/architecture/decisions.md`.
- Read `docs/known-issues.md` so you do not redo work that is already known to
  be missing.
- For a large change, open an issue first and describe the approach.

## Rules

1. Original software is written in Rust. Shell scripts are only for build and
   boot glue.
2. No new dependency without a licence check. Add it to `docs/third-party.md`.
3. No hardcoded colours. Use `system-theme` tokens.
4. No guessed hardware readings. Use `Reading` and report "unavailable" with a
   reason.
5. No secret in the repository. No API key, token, password or private key. The
   system must work without one.
6. No telemetry.
7. Every user-facing effect must be switchable off.
8. Do not claim a feature works until you have run it.

## Workflow

```sh
scripts/check.sh          # format, clippy, tests, preview
```

Then:

1. Commit with a short present-tense subject and a body that says why.
2. Open a pull request and describe what you tested and what you could not test.
3. Keep the branch focused on one change.

## Code style

- `rustfmt` and `clippy -D warnings` must pass.
- Public items get a doc comment that says what the item does, not how.
- Errors are typed with `thiserror`; no `unwrap()` on input from the user, the
  filesystem or the kernel. `expect()` is allowed only where the invariant is
  local and provable, and the message must say what it is.
- Tests must not depend on the machine: record file contents as constants and
  parse them.
- Write the reason in a comment when the code is not obvious. Do not comment
  what the code already says.

## Adding a dependency

Prefer the standard library. If a crate is needed, check that it is maintained,
that it builds on Linux, and that its licence is on the allowed list in
`docs/third-party.md`. Justify the choice in the pull request.

## Reporting a bug

Include the output of `cargo --version`, the commands you ran, and what you
expected. For a rendering bug, attach the PNG and the command that produced it.

## Translations and docs

Documentation is in ASD-STE100 style: short sentences, active voice, common
words. Write "the service writes the file", not "the file is written by the
service".
