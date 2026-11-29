# Security policy

FlowKVM injects keyboard and mouse input, so security bugs can let someone type on your machine.
Please report them privately.

## Reporting a vulnerability

Use **GitHub → Security → Report a vulnerability** (private security advisory) on this
repository. Please do not open a public issue.

Include the version, both machines' roles, steps to reproduce and the impact you observed.
You can expect an acknowledgement within a few days. Fixes ship as a new release, which installed
copies pick up through the built-in updater.

## Supported versions

Only the latest release receives security fixes.

## Scope

The design and threat model are described in [docs/SECURITY.md](docs/SECURITY.md). Bypassing
Windows' own protections (UAC, secure desktop, UIPI) is out of scope by design: FlowKVM never
attempts it.
