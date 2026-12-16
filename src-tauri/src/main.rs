// SPDX-License-Identifier: AGPL-3.0-only
// Hides the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let first = args.get(1).map(String::as_str).unwrap_or("");
    // `beryl mcp --client <name>`: the stdio bridge for MCP clients that only speak stdio.
    // Never call `attach_console()` here: MCP communicates strictly over inherited stdio pipes,
    // and attaching a parent console can hijack or break redirected handles on Windows.
    if first == "mcp" {
        std::process::exit(beryl_lib::mcp::shim::run(&args[2..]));
    }
    // `beryl tree|find|query|lint|export …`: the command line.
    if beryl_lib::cli::COMMANDS.contains(&first) {
        attach_console();
        std::process::exit(beryl_lib::cli::run(&args[1..]));
    }
    beryl_lib::run()
}

/// A release build is a windowed app with no console of its own: borrow the terminal it was
/// started from, so the command line's output shows there.
fn attach_console() {
    #[cfg(all(windows, not(debug_assertions)))]
    unsafe {
        use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
