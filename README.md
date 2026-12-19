# Octo Computer Use

Local desktop and browser automation for agents, with one behavior contract exposed through a library API, CLI, and Model Context Protocol (MCP). No model provider required.

**Status: design scaffold.** There is no runnable backend, CLI, or MCP server yet. Examples in the contract are proposals, not installation instructions.

- [Architecture, feature scope and acceptance](docs/architecture.md)
- [Implementation roadmap and issues](docs/roadmap.md)
- [Proposed API, CLI and MCP contract](docs/contract.md)
- [Feature references](docs/references.md)
- [Agent skill](skills/octo-computer-use/SKILL.md)

The first milestone is an accessibility-first macOS adapter tested against a synthetic app in an unlocked test VM. Windows, Linux and browser adapters implement the same contract and advertise only the features they support.
