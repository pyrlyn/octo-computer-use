package ci

import "github.com/pyrlyn/ci/pipeline"

pipeline.#Project

// Actions that only this repository uses; the common ones are in github.com/pyrlyn/ci/steps.
pins: {
	checkoutV6: {repo: "actions/checkout", sha: "d23441a48e516b6c34aea4fa41551a30e30af803", tag: "v6"}
}
