# Security policy

## Reporting a vulnerability

Send a private report to `security@Cobalt OS.invalid` (placeholder: replace with
the real address before the first public release) or use the private security
advisory form on the GitHub repository.

Include what the problem is, how to reproduce it, and what an attacker could do.
Do not open a public issue for a vulnerability.

We aim to answer within seven days. We will agree on a disclosure date with you
and credit you unless you prefer otherwise.

## Supported versions

The project is in early development. There is no supported release yet. Only the
`main` branch receives fixes.

## How this system handles privilege

- Applications never run as root.
- Privileged work is a named D-Bus method, authorised by Polkit, with a check of
  the caller and the arguments. There is no "run this command" interface.
- The base image is read-only at runtime. System changes arrive as a new
  deployment.
- Services run with systemd hardening: `NoNewPrivileges`, `ProtectSystem`,
  `ProtectHome`, `PrivateTmp`, and a restricted address family list where
  possible.

## What this repository must never contain

- Passwords, tokens, API keys, private signing keys or SSH keys.
- Baked user accounts in the image.
- Hidden network endpoints or telemetry.

If you find any of these, report it as a vulnerability.

## Signing and releases

Release images will be signed. The public verification key, the verification
command and the key rotation plan will be published in `docs/security/` before
the first release. Private signing keys stay offline and are never in CI logs,
the repository or the image.

## Dependencies

Dependabot watches Cargo and GitHub Actions. `cargo tree` and `cargo license`
are part of the release check. A dependency that changes licence blocks the
release until `docs/third-party.md` is updated and the change is accepted.
