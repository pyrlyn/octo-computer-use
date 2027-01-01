> [!WARNING]
> **In development.** This project has no stable release yet.

<h1><picture><source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg"><img src="assets/logo.svg" width="32" height="32" align="absmiddle" alt=""></picture> Octo Computer Use</h1>

Local desktop and browser automation for agents, with one behavior contract exposed through a library API, CLI, and Model Context Protocol (MCP). No model provider required.

**Status: synthetic sessions.** The [v1 fixture](docs/contract.md) supports observe, toggle and verify in one persistent process. The first vertical slice reports capabilities through the Rust C ABI, Kotlin/Native CLI and Rust MCP server. It does not control a real desktop. See the [monorepo and build guide](docs/monorepo.md) for tested versus planned targets.

- [Architecture, feature scope and acceptance](docs/architecture.md)
- [Implementation roadmap and issues](docs/roadmap.md)
- [Proposed API, CLI and MCP contract](docs/contract.md)
- [Feature references](docs/references.md)
- [Agent skill](skills/octo-computer-use/SKILL.md)

The separate [macOS guest example](crates/macos/README.md) verified a foreground Accessibility action and scoped 1×/2× captures against a synthetic app in an unlocked Apple Silicon VM. The CLI and MCP still use synthetic sessions only. [Linux guest checks](crates/linux/README.md) verified AT-SPI in three isolated desktop profiles and manually approved window streams through the GNOME and KDE Wayland portals. [Windows guest checks](crates/uia/README.md) verify a real UI Automation checkbox, delayed readback and independent progress during a provider stall. An [opt-in browser test](docs/monorepo.md#local-browser-test) exercises a local checkbox in a disposable browser context.

## SonarCloud

CI-based static analysis runs with the organization-provided `SONAR_TOKEN` on
main pushes and same-repository non-Dependabot pull requests. Automatic Analysis
must be disabled before enabling this workflow. Fork PRs are not given the token.
No coverage report is imported; existing test gates remain independent.
The scan covers Rust, Kotlin and Python, not the C-family files (which require a real compilation database).
