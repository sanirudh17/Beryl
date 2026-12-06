// SPDX-License-Identifier: AGPL-3.0-only
// Hides the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    beryl_lib::run()
}
