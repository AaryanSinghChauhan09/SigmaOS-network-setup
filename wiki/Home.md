# SigmaOS-network-setup

Network bring-up orchestrator: ordered iproute2 step plans for link/addr/gateway/MTU/DNS with rollback.

## Status & Architecture
- **Maturity:** `Beta`
- **Provides:** `network-bringup-planner`, `network-rollback`, `iproute2-renderer`
- **Depends On:** None declared
- **Test Evidence:** 17 tests green; CLI e2e verified (plan→file→rollback roundtrip)
- **Source Modules:** `src/lib.rs`, `src/main.rs`, `src/setup.rs`

## Verification
```sh
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
```
