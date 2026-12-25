// SPDX-License-Identifier: GPL-3.0-or-later
//! Network bring-up orchestrator: ordered step plans for interface
//! configuration (link detect/up, addresses, gateways, MTU, DNS).
//!
//! Produces iproute2 command sequences and rollback plans — mechanism
//! only, no netlink/ioctl execution.

use std::fmt;

/// Errors from config validation and planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupError {
    /// Interface name is empty or contains illegal characters.
    BadIface(String),
    /// CIDR/address string malformed.
    BadAddr(String),
    /// Gateway address malformed.
    BadGateway(String),
    /// MTU out of range (68–65535 per RFC 894; practical max 9216).
    BadMtu(u32),
    /// DNS server address malformed.
    BadDns(String),
    /// Conflicting config: DHCP and static addresses both requested.
    Conflict(&'static str),
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadIface(n) => write!(f, "bad interface name: {n:?}"),
            Self::BadAddr(a) => write!(f, "bad address/CIDR: {a:?}"),
            Self::BadGateway(g) => write!(f, "bad gateway: {g:?}"),
            Self::BadMtu(m) => write!(f, "bad MTU {m} (valid 68–9216)"),
            Self::BadDns(d) => write!(f, "bad DNS server: {d:?}"),
            Self::Conflict(c) => write!(f, "conflicting config: {c}"),
        }
    }
}

impl std::error::Error for SetupError {}

/// Static interface configuration to bring up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfaceConfig {
    /// Interface name (e.g. `eth0`, `enp3s0`, `wlan0`).
    pub name: String,
    /// Use DHCP instead of static addressing.
    pub dhcp: bool,
    /// Static CIDR addresses (e.g. `192.168.1.10/24`).
    pub addrs: Vec<String>,
    /// Default gateways.
    pub gateways: Vec<String>,
    /// Interface MTU override.
    pub mtu: Option<u32>,
    /// DNS servers (rendered to resolv.conf-style lines).
    pub dns: Vec<String>,
}

impl IfaceConfig {
    /// Minimal static config: name only.
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            dhcp: false,
            addrs: Vec::new(),
            gateways: Vec::new(),
            mtu: None,
            dns: Vec::new(),
        }
    }

    /// Builder: enable DHCP (clears static addrs).
    pub fn dhcp(mut self) -> Self {
        self.dhcp = true;
        self.addrs.clear();
        self
    }

    /// Builder: add a CIDR.
    pub fn addr(mut self, cidr: &str) -> Self {
        self.addrs.push(cidr.to_string());
        self
    }

    /// Builder: add a gateway.
    pub fn gateway(mut self, gw: &str) -> Self {
        self.gateways.push(gw.to_string());
        self
    }

    /// Builder: set MTU.
    pub fn mtu(mut self, mtu: u32) -> Self {
        self.mtu = Some(mtu);
        self
    }

    /// Builder: add a DNS server.
    pub fn dns(mut self, server: &str) -> Self {
        self.dns.push(server.to_string());
        self
    }

    /// Validate the config; returns the first error found.
    pub fn validate(&self) -> Result<(), SetupError> {
        if self.name.is_empty()
            || self.name.len() > 15
            || !self
                .name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            return Err(SetupError::BadIface(self.name.clone()));
        }
        if self.dhcp && !self.addrs.is_empty() {
            return Err(SetupError::Conflict(
                "dhcp and static addresses are mutually exclusive",
            ));
        }
        for a in &self.addrs {
            validate_cidr(a)?;
        }
        for g in &self.gateways {
            if g.parse::<std::net::Ipv4Addr>().is_err() && g.parse::<std::net::Ipv6Addr>().is_err()
            {
                return Err(SetupError::BadGateway(g.clone()));
            }
        }
        if let Some(m) = self.mtu {
            if !(68..=9216).contains(&m) {
                return Err(SetupError::BadMtu(m));
            }
        }
        for d in &self.dns {
            if d.parse::<std::net::IpAddr>().is_err() {
                return Err(SetupError::BadDns(d.clone()));
            }
        }
        Ok(())
    }
}

fn validate_cidr(s: &str) -> Result<(), SetupError> {
    let Some((addr, prefix)) = s.split_once('/') else {
        return Err(SetupError::BadAddr(s.to_string()));
    };
    if addr.parse::<std::net::IpAddr>().is_err() {
        return Err(SetupError::BadAddr(s.to_string()));
    }
    let p: u32 = prefix
        .parse()
        .map_err(|_| SetupError::BadAddr(s.to_string()))?;
    let is_v6 = addr.contains(':');
    let max = if is_v6 { 128 } else { 32 };
    if p > max {
        return Err(SetupError::BadAddr(s.to_string()));
    }
    Ok(())
}

/// One step in a bring-up (or rollback) plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Ensure link is up (`ip link set dev X up`).
    LinkUp(String),
    /// Add a CIDR address.
    AddrAdd {
        /// Interface.
        iface: String,
        /// CIDR.
        cidr: String,
    },
    /// Remove a CIDR address (rollback of AddrAdd).
    AddrDel {
        /// Interface.
        iface: String,
        /// CIDR.
        cidr: String,
    },
    /// Set MTU.
    MtuSet {
        /// Interface.
        iface: String,
        /// MTU value.
        mtu: u32,
    },
    /// Restore MTU to 1500 (conservative rollback).
    MtuReset(String),
    /// Add a default route via gateway.
    GwAdd {
        /// Interface.
        iface: String,
        /// Gateway address.
        gateway: String,
    },
    /// Delete a default route (rollback of GwAdd).
    GwDel {
        /// Interface.
        iface: String,
        /// Gateway address.
        gateway: String,
    },
    /// Start DHCP client on the interface.
    DhcpStart(String),
    /// Stop DHCP client / release lease (rollback of DhcpStart).
    DhcpStop(String),
    /// Emit DNS server lines for resolv.conf.
    DnsSet(Vec<String>),
    /// Bring the link down (rollback of LinkUp).
    LinkDown(String),
    /// Post-config verification step (caller-defined check).
    Verify(String),
}

impl Step {
    /// Render the step as an iproute2/shell command line.
    pub fn render(&self) -> String {
        match self {
            Self::LinkUp(i) => format!("ip link set dev {i} up"),
            Self::AddrAdd { iface, cidr } => format!("ip addr add {cidr} dev {iface}"),
            Self::AddrDel { iface, cidr } => format!("ip addr del {cidr} dev {iface}"),
            Self::MtuSet { iface, mtu } => format!("ip link set dev {iface} mtu {mtu}"),
            Self::MtuReset(i) => format!("ip link set dev {i} mtu 1500"),
            Self::GwAdd { iface, gateway } => {
                format!("ip route replace default via {gateway} dev {iface}")
            }
            Self::GwDel { iface, gateway } => {
                format!("ip route del default via {gateway} dev {iface}")
            }
            Self::DhcpStart(i) => {
                format!("dhclient {i}   # or: networkctl reload / systemd-networkd")
            }
            Self::DhcpStop(i) => format!("dhclient -r {i}  # or: networkctl reconfigure {i}"),
            Self::DnsSet(servers) => {
                let mut s = String::from("# /etc/resolv.conf\n");
                for srv in servers {
                    s.push_str(&format!("nameserver {srv}\n"));
                }
                s
            }
            Self::LinkDown(i) => format!("ip link set dev {i} down"),
            Self::Verify(i) => format!("# verify: ip -br addr show dev {i} && ping -c1 -W2 <gw>"),
        }
    }
}

/// Ordered bring-up plan for a validated config.
pub fn plan(cfg: &IfaceConfig) -> Result<Vec<Step>, SetupError> {
    cfg.validate()?;
    let mut steps = vec![Step::LinkUp(cfg.name.clone())];
    if cfg.dhcp {
        steps.push(Step::DhcpStart(cfg.name.clone()));
    } else {
        for a in &cfg.addrs {
            steps.push(Step::AddrAdd {
                iface: cfg.name.clone(),
                cidr: a.clone(),
            });
        }
    }
    if let Some(m) = cfg.mtu {
        steps.push(Step::MtuSet {
            iface: cfg.name.clone(),
            mtu: m,
        });
    }
    for g in &cfg.gateways {
        steps.push(Step::GwAdd {
            iface: cfg.name.clone(),
            gateway: g.clone(),
        });
    }
    if !cfg.dns.is_empty() {
        steps.push(Step::DnsSet(cfg.dns.clone()));
    }
    steps.push(Step::Verify(cfg.name.clone()));
    Ok(steps)
}

/// Rollback plan undoing a (possibly partial) bring-up.
///
/// `executed` is the prefix of `plan()` steps that ran before failure.
/// Order is reversed; MTU is reset conservatively; DHCP is released.
pub fn rollback(executed: &[Step]) -> Vec<Step> {
    let mut out = Vec::new();
    for step in executed.iter().rev() {
        match step {
            Step::AddrAdd { iface, cidr } => out.push(Step::AddrDel {
                iface: iface.clone(),
                cidr: cidr.clone(),
            }),
            Step::GwAdd { iface, gateway } => out.push(Step::GwDel {
                iface: iface.clone(),
                gateway: gateway.clone(),
            }),
            Step::MtuSet { iface, .. } => out.push(Step::MtuReset(iface.clone())),
            Step::DhcpStart(i) => out.push(Step::DhcpStop(i.clone())),
            Step::LinkUp(i) => out.push(Step::LinkDown(i.clone())),
            _ => {}
        }
    }
    out
}

/// Parse a line produced by [`Step::render`] back into a [`Step`].
/// Returns `None` for comments/blank/unrecognized lines.
pub fn parse_rendered(line: &str) -> Option<Step> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let toks: Vec<&str> = line.split_whitespace().collect();
    match toks.as_slice() {
        ["ip", "link", "set", "dev", iface, "up"] => Some(Step::LinkUp((*iface).to_string())),
        ["ip", "addr", "add", cidr, "dev", iface] => Some(Step::AddrAdd {
            iface: (*iface).to_string(),
            cidr: (*cidr).to_string(),
        }),
        ["ip", "link", "set", "dev", iface, "mtu", mtu] => {
            mtu.parse::<u32>().ok().map(|m| Step::MtuSet {
                iface: (*iface).to_string(),
                mtu: m,
            })
        }
        ["ip", "route", "replace", "default", "via", gw, "dev", iface] => Some(Step::GwAdd {
            iface: (*iface).to_string(),
            gateway: (*gw).to_string(),
        }),
        ["dhclient", iface, ..] => Some(Step::DhcpStart((*iface).to_string())),
        _ => {
            // resolv.conf lines: "nameserver <ip>"
            if toks.len() == 2 && toks[0] == "nameserver" {
                return Some(Step::DnsSet(vec![(toks[1]).to_string()]));
            }
            None
        }
    }
}

/// Parse a rendered plan file into steps. `nameserver` lines are
/// coalesced into a single `DnsSet` step.
pub fn parse_plan_text(text: &str) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut dns: Vec<String> = Vec::new();
    let flush_dns = |steps: &mut Vec<Step>, dns: &mut Vec<String>| {
        if !dns.is_empty() {
            steps.push(Step::DnsSet(std::mem::take(dns)));
        }
    };
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("nameserver ") {
            dns.push(rest.trim().to_string());
            continue;
        }
        flush_dns(&mut steps, &mut dns);
        if let Some(s) = parse_rendered(t) {
            steps.push(s);
        }
    }
    flush_dns(&mut steps, &mut dns);
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_plan_order() {
        let cfg = IfaceConfig::new("eth0")
            .addr("192.168.1.10/24")
            .gateway("192.168.1.1")
            .mtu(9000)
            .dns("1.1.1.1");
        let steps = plan(&cfg).unwrap();
        assert_eq!(steps[0], Step::LinkUp("eth0".into()));
        assert!(matches!(steps[1], Step::AddrAdd { .. }));
        assert!(matches!(steps[2], Step::MtuSet { mtu: 9000, .. }));
        assert!(matches!(steps[3], Step::GwAdd { .. }));
        assert!(matches!(steps[4], Step::DnsSet(_)));
        assert!(matches!(steps[5], Step::Verify(_)));
    }

    #[test]
    fn dhcp_plan() {
        let cfg = IfaceConfig::new("wlan0").dhcp().gateway("192.168.0.1");
        let steps = plan(&cfg).unwrap();
        assert!(steps.iter().any(|s| matches!(s, Step::DhcpStart(_))));
        assert!(!steps.iter().any(|s| matches!(s, Step::AddrAdd { .. })));
    }

    #[test]
    fn validation_rejects_bad_input() {
        assert!(IfaceConfig::new("bad name!")
            .addr("1.2.3.4/24")
            .validate()
            .is_err());
        assert!(IfaceConfig::new("eth0")
            .addr("999.1.1.1/24")
            .validate()
            .is_err());
        assert!(IfaceConfig::new("eth0")
            .addr("1.2.3.4/33")
            .validate()
            .is_err());
        assert!(IfaceConfig::new("eth0")
            .addr("1.2.3.4/24")
            .gateway("not-an-ip")
            .validate()
            .is_err());
        assert!(IfaceConfig::new("eth0").mtu(10).validate().is_err());
        assert!(IfaceConfig::new("eth0")
            .dhcp()
            .addr("1.2.3.4/24")
            .validate()
            .is_err());
        // v6 CIDR ok
        assert!(IfaceConfig::new("eth0")
            .addr("fd00::1/64")
            .validate()
            .is_ok());
    }

    #[test]
    fn rollback_inverts() {
        let cfg = IfaceConfig::new("eth0")
            .addr("10.0.0.5/8")
            .gateway("10.0.0.1")
            .mtu(1400);
        let steps = plan(&cfg).unwrap();
        // simulate failure after step 3 (LinkUp, AddrAdd, MtuSet)
        let rb = rollback(&steps[..3]);
        assert_eq!(rb[0], Step::MtuReset("eth0".into()));
        assert!(matches!(rb[1], Step::AddrDel { .. }));
        assert_eq!(rb[2], Step::LinkDown("eth0".into()));
    }

    #[test]
    fn render_commands() {
        assert_eq!(
            Step::LinkUp("eth0".into()).render(),
            "ip link set dev eth0 up"
        );
        assert_eq!(
            Step::AddrAdd {
                iface: "eth0".into(),
                cidr: "1.2.3.4/24".into()
            }
            .render(),
            "ip addr add 1.2.3.4/24 dev eth0"
        );
        let dns = Step::DnsSet(vec!["1.1.1.1".into(), "8.8.8.8".into()]).render();
        assert!(dns.contains("nameserver 1.1.1.1") && dns.contains("nameserver 8.8.8.8"));
    }
}

#[cfg(test)]
mod roundtrip_tests {
    use super::*;

    #[test]
    fn render_parse_roundtrip() {
        let cfg = IfaceConfig::new("eth0")
            .addr("10.0.0.5/8")
            .gateway("10.0.0.1")
            .mtu(1400)
            .dns("1.1.1.1")
            .dns("8.8.8.8");
        let steps = plan(&cfg).unwrap();
        let text: String = steps.iter().map(|s| s.render() + "\n").collect();
        let parsed = parse_plan_text(&text);
        // LinkUp, AddrAdd, MtuSet, GwAdd, DnsSet(coalesced), (Verify skipped)
        assert_eq!(parsed.len(), 5);
        assert_eq!(parsed[0], Step::LinkUp("eth0".into()));
        assert!(matches!(parsed[1], Step::AddrAdd { .. }));
        assert!(matches!(parsed[2], Step::MtuSet { mtu: 1400, .. }));
        assert!(matches!(parsed[3], Step::GwAdd { .. }));
        match &parsed[4] {
            Step::DnsSet(d) => assert_eq!(d, &vec!["1.1.1.1".to_string(), "8.8.8.8".to_string()]),
            other => panic!("expected DnsSet, got {other:?}"),
        }
    }
}
