# Security Policy

## Reporting a Vulnerability

Do **not** open a public issue for security vulnerabilities.

Please report vulnerabilities privately to the maintainer via GitHub Security Advisories on this repository. Include:
- Affected component/module and commit or version.
- Steps to reproduce using synthetic test devices and data.
- Expected vs. actual behavior and potential impact.

Do not include private keys, pairing secrets, contacts, notification payloads, or raw unredacted logs in reports.

## Security Boundaries

Unify is designed around explicit, local-first trust:
- Discovery is untrusted; peer authentication uses pinned public keys and mutual TLS 1.3.
- Pairing requires interactive owner approval on both endpoints.
- Every request checks four independent gates: trusted identity, local grant, current OS permission, and active session consent/lease.
- No remote shell, silent capture, background keylogging, or bypassing OS permission/lock boundaries.
