# SigmaOS-network-setup

Network bring-up orchestrator: ordered iproute2 step plans for link/addr/gateway/MTU/DNS with rollback

**Status:** Beta · stability `beta` · rust · GPL-3.0-or-later

## Component Contract

- **Provides:** `network-bringup-planner`, `network-rollback`, `iproute2-renderer`
- **Depends on:** none declared
- **Test evidence:** `17 tests green; CLI e2e verified (plan→file→rollback roundtrip)`
- **Next milestone:** netlink backend, Wi-Fi steps, bond/VLAN, networkd renderer

## Modules

- `lan_transfer`
- `setup`

## Overview

Network bring-up orchestrator — produces ordered iproute2 command plans
for interface configuration with rollback support.

- **Category:** System Services
- **Engine:** network-setup
- **Tier:** 2
- **Language:** Rust
- **Provides:** bring-up planner, rollback planner, plan renderer/parser

## What it does

- **`IfaceConfig`** — interface name, DHCP or static CIDRs, gateways,
  MTU, DNS servers; `validate()` rejects bad ifaces/CIDRs/gateways/
  MTU (68–9216)/DNS and DHCP+static conflicts.
- **`plan()`** — ordered `Step`s: `LinkUp` → `AddrAdd`/`DhcpStart` →
  `MtuSet` → `GwAdd` → `DnsSet` → `Verify`.
- **`rollback()`** — inverts executed steps: `AddrDel`, `GwDel`,
  `MtuReset` (1500), `DhcpStop`, `LinkDown`.
- **`Step::render()`** — real iproute2/resolv.conf command strings;
  **`parse_rendered`/`parse_plan_text`** — round-trip parser so saved
  plan files can be rolled back (`nameserver` lines coalesced).
- CLI `plan <iface> [--dhcp|--addr|--gw|--mtu|--dns]`, `rollback
  <plan-file> [--steps N]`, `demo`.

## Honest limits

Plan/render layer only — **no netlink/ioctl execution**; callers run
the rendered commands. No NetworkManager/D-Bus integration, no Wi-Fi
association, no bond/VLAN awareness (those belong to
`SigmaOS-network-manager`/`network-interface`).

## Build & Test

```sh
cargo build
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --all -- --check
```

Part of the [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS)
multi-repository component ecosystem.

## License

GPL-3.0-or-later — see [LICENSE](../LICENSE).

## See Also

- [SigmaOS](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet connector & registry
- [SigmaOS-meta](https://github.com/AaryanSinghChauhan09/SigmaOS-meta) — fleet status & agent guide
- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — bootable images + installers

## Links

- [Repository](https://github.com/AaryanSinghChauhan09/SigmaOS-network-setup)
- [README](../README.md) · [AGENTS](../AGENTS.md) · [COMPONENT.toml](../COMPONENT.toml)
- [SigmaOS Fleet Registry](https://github.com/AaryanSinghChauhan09/SigmaOS)
- [SigmaOS Documentation](https://github.com/AaryanSinghChauhan09/SigmaOS/wiki)
