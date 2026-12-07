// SPDX-License-Identifier: AGPL-3.0-only
// Hides the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `beryl mcp --client <name>`: the stdio bridge for MCP clients that only speak stdio.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("mcp") {
        std::process::exit(beryl_lib::mcp::shim::run(&args[2..]));
    }
    beryl_lib::run()
}
