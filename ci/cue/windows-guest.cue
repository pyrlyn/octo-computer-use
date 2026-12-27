package ci

workflows: "windows-guest": {
	name: "Windows UIA guest"
	on: {
		workflow_dispatch: inputs: dual: {
			type:        "boolean"
			description: "Provision a signed virtual monitor on a disposable Windows VM"
			default:     false
		}
		push: {
			branches: ["codex/*-guest"]
			paths: [
				".github/workflows/windows-guest.yml",
				"crates/uia/**",
				"crates/windows/**",
				"crates/core/**",
				"Cargo.lock",
			]
		}
	}
	permissions: contents: "read"
	jobs: guest: {
		"runs-on":         "windows-2025"
		"timeout-minutes": 10
		env: OCTO_DUAL: "${{ inputs.dual || (github.event_name == 'push' && endsWith(github.ref, '-dpi-guest')) }}"
		steps: [{
			uses: pins.checkoutV6.ref
			with: "persist-credentials": false
		}, {
			name: "Check the input desktop of this disposable VM"
			run: """
				if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Hosted VM required' }
				clang -std=c17 -Wall -Wextra -Werror crates/uia/fixture.c -o octo-fixture.exe -luser32
				if ($LASTEXITCODE) { exit $LASTEXITCODE }
				.\\octo-fixture.exe --desktop

				"""
		}, {
			name: "Extend guest desktop"
			if:   "env.OCTO_DUAL == 'true'"
			run:  "./crates/uia/guest/displays.ps1"
		}, {
			name: "Native Windows tests"
			run:  "cargo test --locked -p octo-windows -p octo-uia"
		}, {
			name: "Verify live UI Automation against the synthetic child"
			run: """
				cargo build --locked -p octo-uia --example uia_guest
				if ($LASTEXITCODE) { exit $LASTEXITCODE }
				Copy-Item octo-fixture.exe target/debug/examples/
				$extra = @()
				if ($env:OCTO_DUAL -eq 'true') { $extra += '--dual' }
				.\\target\\debug\\examples\\uia_guest.exe --approved-guest @extra

				"""
		}]
	}
}
