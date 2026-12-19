# Feature references

Compare user-visible behaviors, not implementation languages. These references inform the design; their source is not vendored and no external provider is required.

| Reference | Adopt as an Octo feature | Do not inherit |
| --- | --- | --- |
| [Gemini Computer Use preview](https://github.com/google-gemini/computer-use-preview) and [model integration guide](https://ai.google.dev/gemini-api/docs/computer-use) | Separate the decision maker from execution; give the agent new observation evidence after an action; use an isolated browser fixture to test the loop. | Model-specific action schemas, an API key requirement, or pixels as the only way to identify controls. |
| [Open Computer Use](https://github.com/iFurySt/open-computer-use) | Accessibility-first interaction, a reusable MCP entry point, and separated platform adapters. Test whether targeting can avoid disturbing foreground work. | Locked-session control, automatic security grants, client configuration changes without consent, or assuming all platforms can perform the same actions. |

Octo's focus: one portable contract for three entry points; explicit target scope and freshness; reproducible tests for failure cases as well as the happy path.
