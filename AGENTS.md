# Working on Octo Computer Use

Before changes, read the current
[Pyrlyn organization policy](https://github.com/pyrlyn/.github/blob/main/docs/Home.md),
including the Markdown filename rule. Apply only
[engineering profiles](https://github.com/pyrlyn/.github/blob/main/docs/profiles/index.md)
relevant to this repository.

Follow more-specific project and nested agent instructions without silently waiving
mandatory organization safety or owner-approval rules. If applicable instructions conflict
or the canonical policy is unavailable for a policy-sensitive change, ask the maintainer.

Start with [the roadmap](docs/roadmap.md), [the contract](docs/contract.md), [the architectural boundaries](docs/architecture.md), and [the reference decisions](docs/references.md). The [usage skill](skills/octo-computer-use/SKILL.md) is for users of Octo, not a substitute for repository tests.

- Use one issue and isolated branch/worktree per deliverable. Check current work before starting; keep independent platform changes in separate PRs. Include exact base/head, commands, results, and unsupported cases.
- Keep shared behavior in the Rust core and thin transports. Platform-specific logic stays in its adapter. Do not claim a capability based on cross-compilation, mocks, or a job that skipped native tests.
- Test fake transport parity first. Native acceptance uses an unlocked, explicitly authorized guest and synthetic fixture. Assert resulting state and reject stale refs, ambiguity, wrong focus, denied permission, unsupported features and uncertain retries.
- Never widen target scope, unlock the desktop, auto-grant permissions, operate on the host without authorization, or upload raw user screens, credentials or real-session traces.
- Review license and notices at a pinned commit before bringing in code. Record the exact path, revision, license, modifications and tests in THIRD_PARTY_NOTICES.md. Do not treat a linked idea as imported code.
- Update the roadmap, contract and usage skill when behavior changes. Keep commands out of install instructions until they run. Leave issues open until their acceptance evidence is verified.

## CI workflows

The project-specific CUE definitions are in `ci/cue` and use [pyrlyn/ci](https://github.com/pyrlyn/ci).
Follow the [CUE-generated CI profile](https://github.com/pyrlyn/.github/blob/main/docs/profiles/ci-cue.md).
Use these actual generator commands:

```bash
bash ci/cue/gen.sh         # write the workflows
bash ci/cue/gen.sh check   # fail when they differ
bash ci/cue/gen.sh update  # take the newest pyrlyn/ci, then write them
```
