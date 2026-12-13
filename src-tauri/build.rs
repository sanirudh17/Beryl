// SPDX-License-Identifier: AGPL-3.0-only
fn main() {
    // The version comes from package.json (tauri.conf.json points there), which Cargo does not
    // watch: without this a version bump left the old version in the exe, and the updater kept
    // offering the release already installed.
    println!("cargo:rerun-if-changed=../package.json");
    tauri_build::build()
}
