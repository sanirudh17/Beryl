// SPDX-License-Identifier: AGPL-3.0-only
//! Console-subsystem shim for `beryl` on Windows.
//!
//! Because `beryl.exe` uses `#![windows_subsystem = "windows"]` so double-clicking it never flashes
//! a console window, running it from PowerShell or `cmd.exe` returns immediately without waiting
//! for output, and `.cmd` wrappers detach stdio pipes. This tiny console-subsystem binary forwards
//! CLI and `mcp` invocations to `beryl.exe` with inherited stdio handles and waits for its exit
//! code; with no arguments it spawns the GUI detached and exits immediately.

use std::path::PathBuf;
use std::process::{Command, Stdio};

fn target_exe() -> Result<PathBuf, String> {
    let here = std::env::current_exe().map_err(|e| format!("cannot locate shim: {e}"))?;
    let beside = here.with_file_name(if cfg!(windows) { "beryl.exe" } else { "beryl" });
    if beside.is_file() && beside != here {
        return Ok(beside);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let installed = PathBuf::from(local).join("Beryl").join("beryl.exe");
        if installed.is_file() {
            return Ok(installed);
        }
    }
    Err(format!(
        "could not find beryl.exe beside {} or in %LOCALAPPDATA%\\Beryl",
        here.display()
    ))
}

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let exe = match target_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("beryl: {e}");
            std::process::exit(1);
        }
    };

    // Launching with no arguments opens the GUI app without holding the terminal open.
    if args.is_empty() {
        let mut cmd = Command::new(&exe);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0000_0008 | 0x0000_0200); // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        }
        match cmd.spawn() {
            Ok(_) => std::process::exit(0),
            Err(e) => {
                eprintln!("beryl: could not start {}: {e}", exe.display());
                std::process::exit(1);
            }
        }
    }

    // CLI and `mcp` invocations inherit stdio pipes directly and wait synchronously.
    let status = Command::new(&exe)
        .args(&args)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status();

    match status {
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("beryl: could not run {}: {e}", exe.display());
            std::process::exit(1);
        }
    }
}
