# Parallel integration tests can exhaust file descriptors

On a many-core developer machine, `cargo test --workspace --all-targets`
started all 33 Teams round-trip tests together. Each starts gateways,
runner processes and HTTP fixtures. With the shell's low open-file limit,
Wiremock failed to create a Tokio runtime with `Too many open files`
(OS error 24). Other tests then timed out waiting for replies or logged
JWKS lookup failures after a fixture had shut down. Independent worktrees
reproduced the same failure.

Check the first fixture failure before diagnosing the downstream auth or
reply errors. Bound test concurrency and raise the process limit when
running the suite on such a machine:

```sh
ulimit -n 8192
RUST_TEST_THREADS=4 cargo test --workspace --all-targets
```

`CARGO_BUILD_JOBS` limits compilation, not Rust test concurrency. Keep the
full suite and its assertions; reducing concurrent fixtures does not skip tests.
