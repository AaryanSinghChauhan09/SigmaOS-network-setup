# SigmaOS-network-setup — Status

> **Last Inspected:** 2026-12-25 | **Component ID:** `sigmaos-network-setup` | **License:** `GPL-3.0-or-later`

## 1. Current Working Status

- **Description:** Network bring-up orchestrator — ordered iproute2 plans with rollback
- **Working State**: Working — CLI verified end-to-end
- **Declared Maturity**: Beta
- **Test Evidence**: 17 tests green (plan ordering static/dhcp, validation rejections incl. v6 CIDR accept, rollback inversion, render commands, render→parse roundtrip with DNS coalescing); e2e: `plan eth0 --addr/--gw/--mtu/--dns` → correct iproute2 lines, `rollback plan.txt --steps 4` → gw-del/mtu-reset/addr-del/link-down, bad CIDR exits 1.
- **Next Milestone**: netlink execution backend, Wi-Fi association steps, bond/VLAN step types, systemd-networkd .network renderer
- **CI Workflows**: scaffold workflows present; candidate for `cargo test` matrix
- **Git State**: Local commit; GitHub repo creation pending (rate limit)

## 2. What's implemented

`setup.rs` (`IfaceConfig`+validate; `Step` 11 variants + `render`; `plan`; `rollback`; `parse_rendered`/`parse_plan_text` round-trip) · CLI `plan`/`rollback`/`demo`.

## 3. Architecture

Single mechanism-only module over the fleet `ComponentLifecycle` scaffold; pure planning, no unsafe, no netlink.

## 4. Honest limits & scope split

Orchestration/planning layer — distinct from published `SigmaOS-network-config` (CIDR model), `network-manager` (declarative config), `network-interface` (live ip(8) ops). This owns step sequencing + rollback.

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `Beta`
- **Next milestone:** netlink backend, Wi-Fi steps, bond/VLAN, networkd renderer
- **Test evidence:** 17 tests green; CLI e2e verified (plan→file→rollback roundtrip)
- Declared next milestone: netlink backend, Wi-Fi steps, bond/VLAN, networkd renderer
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
