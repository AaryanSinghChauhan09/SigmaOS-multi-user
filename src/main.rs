#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-multiuser — multi-user state CLI.
//!
//! Usage: sigmaos-multiuser status|checklist|sessions|inittab [file]

use multi_user as lib;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: sigmaos-multiuser <status|checklist|sessions|inittab>");
        return ExitCode::from(2);
    }
    match args[1].as_str() {
        "status" => {
            let dt = lib::default_target().unwrap_or_else(|| "unknown".into());
            println!("default target: {dt}");
            println!("multi-user ready: {}", lib::multiuser_ready());
            println!("rescue/emergency: {}", lib::in_rescue());
            match lib::capacity_check(10) {
                Some((n, warn)) => println!("sessions: {n}{}", if warn { " (HIGH)" } else { "" }),
                None => println!("sessions: unknown (loginctl unavailable)"),
            }
            if lib::multiuser_ready() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        "checklist" => {
            let mut bad = false;
            for (u, s) in lib::checklist() {
                let mark = match s {
                    lib::TargetState::Active => "ok",
                    lib::TargetState::Failed => "FAIL",
                    _ => "----",
                };
                if s == lib::TargetState::Failed {
                    bad = true;
                }
                println!("{mark:<5} {u:<32} {s:?}");
            }
            if bad {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        "sessions" => match lib::session_count() {
            Some(n) => {
                println!("{n} active session(s)");
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("loginctl unavailable");
                ExitCode::FAILURE
            }
        },
        "inittab" => {
            let f = args
                .get(2)
                .cloned()
                .unwrap_or_else(|| "/etc/inittab".into());
            match std::fs::read_to_string(&f) {
                Ok(t) => {
                    for (lvl, act) in lib::parse_inittab(&t) {
                        println!("runlevel {lvl}: {act}");
                    }
                    if let Some(d) = lib::inittab_default(&t) {
                        println!("default runlevel: {d}");
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{f}: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("usage: sigmaos-multiuser <status|checklist|sessions|inittab>");
            ExitCode::from(2)
        }
    }
}
