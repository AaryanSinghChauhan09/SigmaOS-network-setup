#![forbid(unsafe_code)]

//! network-setup — interface bring-up plan CLI.
//!
//! Commands:
//!   plan <iface> [--dhcp] [--addr CIDR]... [--gw IP]... [--mtu N] [--dns IP]...
//!   rollback <steps-file>   invert a saved plan prefix
//!   demo                    static + dhcp plans with rollback demo

use sigmaos_network_setup_lib::setup::{self, IfaceConfig};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        eprintln!("usage: network-setup plan <iface> [opts] | rollback <file> | demo");
        return ExitCode::from(2);
    };
    match cmd {
        "demo" => {
            let static_cfg = IfaceConfig::new("eth0")
                .addr("192.168.1.10/24")
                .gateway("192.168.1.1")
                .mtu(9000)
                .dns("1.1.1.1")
                .dns("8.8.8.8");
            let dhcp_cfg = IfaceConfig::new("wlan0").dhcp();
            for cfg in [&static_cfg, &dhcp_cfg] {
                match setup::plan(cfg) {
                    Ok(steps) => {
                        println!("=== plan for {} ({} steps)", cfg.name, steps.len());
                        for s in &steps {
                            println!("  {}", s.render());
                        }
                        // simulate failure after 2 steps → rollback
                        if steps.len() > 2 {
                            println!("--- rollback of first 2 steps:");
                            for s in setup::rollback(&steps[..2]) {
                                println!("  {}", s.render());
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("error: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            ExitCode::SUCCESS
        }
        "plan" => {
            let Some(iface) = args.get(1) else {
                eprintln!("usage: network-setup plan <iface> [--dhcp] [--addr CIDR]... [--gw IP]... [--mtu N] [--dns IP]...");
                return ExitCode::from(2);
            };
            let mut cfg = IfaceConfig::new(iface);
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--dhcp" => cfg = cfg.dhcp(),
                    "--addr" => {
                        i += 1;
                        let Some(v) = args.get(i) else {
                            return ExitCode::from(2);
                        };
                        cfg = cfg.addr(v);
                    }
                    "--gw" => {
                        i += 1;
                        let Some(v) = args.get(i) else {
                            return ExitCode::from(2);
                        };
                        cfg = cfg.gateway(v);
                    }
                    "--mtu" => {
                        i += 1;
                        let Some(v) = args.get(i) else {
                            return ExitCode::from(2);
                        };
                        match v.parse::<u32>() {
                            Ok(m) => cfg = cfg.mtu(m),
                            Err(_) => {
                                eprintln!("error: bad mtu {v}");
                                return ExitCode::from(2);
                            }
                        }
                    }
                    "--dns" => {
                        i += 1;
                        let Some(v) = args.get(i) else {
                            return ExitCode::from(2);
                        };
                        cfg = cfg.dns(v);
                    }
                    other => {
                        eprintln!("unknown flag: {other}");
                        return ExitCode::from(2);
                    }
                }
                i += 1;
            }
            match setup::plan(&cfg) {
                Ok(steps) => {
                    for s in &steps {
                        println!("{}", s.render());
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("error: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "rollback" => {
            let Some(path) = args.get(1) else {
                eprintln!("usage: network-setup rollback <plan-file> [--steps N]");
                return ExitCode::from(2);
            };
            // optional --steps N: only undo the first N executed steps
            let limit = args
                .windows(2)
                .find(|w| w[0] == "--steps")
                .and_then(|w| w[1].parse::<usize>().ok());
            let text = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("error: {path}: {e}");
                    return ExitCode::FAILURE;
                }
            };
            let mut steps = setup::parse_plan_text(&text);
            if let Some(n) = limit {
                steps.truncate(n);
            }
            if steps.is_empty() {
                eprintln!("error: no executable steps found in {path}");
                return ExitCode::FAILURE;
            }
            for s in setup::rollback(&steps) {
                println!("{}", s.render());
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("unknown command: {cmd}");
            ExitCode::from(2)
        }
    }
}
