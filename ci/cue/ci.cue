package ci

import (
	"github.com/pyrlyn/ci/pipeline"
	shared "github.com/pyrlyn/ci/steps"
)

// Order: the tool tests and the workflow check, then the Rust tests, then the browser fixture. A
// failed job stops the rest.
// A pull request starts CI once, when it is opened or marked ready for review; drafts and later
// pushes start nothing. Comment `/ci` or `run ci` on the pull request to run it for the last commit
// (ci-command.yml). `manual-result` copies the result of such a run to the commit.
//
// This is not native acceptance. The macOS, Windows and Linux guest checks need an authorized
// desktop and are run by hand (docs/monorepo.md).

// Installs only the Rust that mise.toml pins; the JDK, Gradle and Moon are not needed here.
_rust: [
	shared.#Checkout & {with: "persist-credentials": false},
	shared.#MiseInstall & {with: install_args: "rust"},
	{
		uses: shared.#Actions.rustCache.ref
		with: "save-if": "${{ github.ref == 'refs/heads/main' }}"
	},
]

workflows: ci: {
	name: "CI"
	on: {
		push: branches:      ["main"]
		pull_request: types: pipeline.#PullRequestTypes
		workflow_dispatch: null
	}
	permissions: contents: "read"

	// A pull request and the manual runs on its branch share a group, so a new run replaces the old one.
	concurrency: pipeline.#Concurrency & {#push: "ref"}
	jobs: {
		workflows: pipeline.#Generated & {#stopRun: true}
		tools: {
			name:              "Python tools"
			if:                pipeline.#NotDraft
			"runs-on":         "ubuntu-24.04"
			"timeout-minutes": 5
			permissions:       pipeline.#StopPermissions
			steps: [
				shared.#Checkout & {with: "persist-credentials": false},
				{
					name:                "Test the fixture QA"
					run:                 "python3 -m unittest -v"
					"working-directory": "tools/fixture-qa"
				},
				{
					name:                "Test the MCP probe"
					run:                 "python3 -m unittest -v"
					"working-directory": "tools/mcp-probe"
				},
				pipeline.#StopRun,
			]
		}
		rust: {
			name:              "Rust workspace and C ABI"
			needs:             ["workflows", "tools"]
			"runs-on":         "ubuntu-24.04"
			"timeout-minutes": 20
			outputs: chromium: "${{ steps.chromium.outputs.found }}"
			steps: [
				for step in _rust {step},
				{name: "Test the workspace", run: "cargo test --locked --workspace"},
				{
					name: "C ABI smoke test against the MCP server"
					run: """
						cargo build --locked -p octo-ffi -p octo-mcp
						bash tools/mcp-probe/abi.sh

						"""
				},
				{
					// The browser fixture starts this exact file and accepts no other.
					name: "Look for the browser of the isolated fixture"
					id:   "chromium"
					run: """
						if [ -x /usr/bin/chromium ]; then found=true; else found=false; fi
						echo "found=$found" >> "$GITHUB_OUTPUT"

						"""
				},
			]
		}
		// Its own job, so that a runner without the browser shows a skipped check and not a passed one.
		browser: {
			name:              "Isolated browser fixture"
			needs:             "rust"
			if:                "needs.rust.outputs.chromium == 'true'"
			"runs-on":         "ubuntu-24.04"
			"timeout-minutes": 15
			steps: [
				for step in _rust {step},
				{
					// Ubuntu 24.04 gives unprivileged user namespaces only to programs with an AppArmor profile
					// that allows them, and has none for this Chromium. Without them its sandbox cannot start.
					name: "Let Chromium start its sandbox"
					run: """
						sysctl --ignore kernel.apparmor_restrict_unprivileged_userns
						sudo apparmor_parser --replace <<EOF
						abi <abi/4.0>,
						include <tunables/global>
						profile octo-chromium $(readlink -f /usr/bin/chromium) flags=(unconfined) {
						  userns,
						}
						EOF

						"""
				},
				{
					// `cargo test` also succeeds when the name matches no test.
					name: "Run the ignored browser test"
					run: """
						set -o pipefail
						cargo test --locked -p octo-browser --lib page::tests::isolated_checkbox -- --ignored --exact | tee browser.log
						grep -q '^test result: ok. 1 passed;' browser.log

						"""
				},
			]
		}
		"manual-result": pipeline.#ManualResult & {needs: ["workflows", "tools", "rust", "browser"]}
	}
}
