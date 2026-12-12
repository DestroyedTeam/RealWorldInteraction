//! Thin MCP executable; protocol adapter and process bootstrap are separate.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(feature = "native-agent-worker")]
mod agent_worker;
#[cfg(any(feature = "legacy-local", test))]
#[cfg_attr(test, allow(dead_code))]
mod bootstrap;
#[cfg(any(feature = "legacy-local", test))]
#[cfg_attr(test, allow(dead_code))]
mod eof_diagnostics;
mod gateway;
#[cfg(feature = "link-fixture")]
mod link_fixture;
#[cfg(any(feature = "legacy-local", test))]
mod server;

use rwi_native_link::device::ToolSurfaceMode;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Debug, Default, PartialEq, Eq)]
struct GatewayCli {
    profile: Option<PathBuf>,
    tool_surface: Option<ToolSurfaceMode>,
}

fn parse_surface_value(raw: &str) -> Option<ToolSurfaceMode> {
    match raw {
        "full" => Some(ToolSurfaceMode::Full),
        "compact" => Some(ToolSurfaceMode::Compact),
        _ => None,
    }
}

fn parse_gateway_cli(args: &[OsString]) -> Option<GatewayCli> {
    let mut parsed = GatewayCli::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].to_str()?;
        if arg == "--profile" {
            let val = args.get(i + 1)?;
            if parsed.profile.replace(PathBuf::from(val)).is_some() {
                return None;
            }
            i += 2;
        } else if arg == "--tool-surface" {
            let val = args.get(i + 1)?.to_str()?;
            let mode = parse_surface_value(val)?;
            if parsed.tool_surface.replace(mode).is_some() {
                return None;
            }
            i += 2;
        } else if let Some(val) = arg.strip_prefix("--tool-surface=") {
            let mode = parse_surface_value(val)?;
            if parsed.tool_surface.replace(mode).is_some() {
                return None;
            }
            i += 1;
        } else {
            return None;
        }
    }
    Some(parsed)
}

fn main() {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() == 1 && (args[0] == "--version" || args[0] == "-V") {
        println!(
            "{}",
            rwi_core::device::build_info::version_banner("rwi-mcp")
        );
        return;
    }
    if args.len() == 1 && args[0] == "--js-worker" {
        if let Err(e) = rwi_js::run() {
            eprintln!("rwi-js worker: {e}");
            std::process::exit(1);
        }
        return;
    }
    if let Some(cli) = parse_gateway_cli(&args) {
        if let Err(e) = gateway::run_with_options(cli.profile.as_deref(), cli.tool_surface) {
            eprintln!("rwi-mcp: {e}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(feature = "legacy-local")]
    bootstrap::run();
    #[cfg(not(feature = "legacy-local"))]
    {
        eprintln!(
            "usage: rwi-mcp [--profile ABS_PRIVATE_PROFILE] [--tool-surface full|compact]; legacy local/harness CLI is not a production mode"
        );
        std::process::exit(1);
    }
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_profile_and_tool_surface_flags_and_rejects_unknown_or_duplicate() {
        assert_eq!(parse_gateway_cli(&os(&[])), Some(GatewayCli::default()));
        assert_eq!(
            parse_gateway_cli(&os(&["--profile", "/tmp/p.json"])),
            Some(GatewayCli {
                profile: Some(PathBuf::from("/tmp/p.json")),
                tool_surface: None,
            })
        );
        assert_eq!(
            parse_gateway_cli(&os(&[
                "--profile",
                "/tmp/p.json",
                "--tool-surface",
                "compact"
            ])),
            Some(GatewayCli {
                profile: Some(PathBuf::from("/tmp/p.json")),
                tool_surface: Some(ToolSurfaceMode::Compact),
            })
        );
        assert_eq!(
            parse_gateway_cli(&os(&["--tool-surface=full", "--profile", "/p"])),
            Some(GatewayCli {
                profile: Some(PathBuf::from("/p")),
                tool_surface: Some(ToolSurfaceMode::Full),
            })
        );
        for bad in [
            &["--tool-surface", "minimal"][..],
            &["--tool-surface"][..],
            &["--tool-surface=compact", "--tool-surface=full"][..],
            &["--profile", "/a", "--profile", "/b"][..],
            &["--unknown"][..],
        ] {
            assert_eq!(parse_gateway_cli(&os(bad)), None, "must reject {bad:?}");
        }
    }
}
