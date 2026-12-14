// SPDX-License-Identifier: AGPL-3.0-only
fn main() {
    // The version comes from package.json (tauri.conf.json points there), which Cargo does not
    // watch: without this a version bump left the old version in the exe, and the updater kept
    // offering the release already installed.
    println!("cargo:rerun-if-changed=../package.json");
    // The same version for the code (`env!("BERYL_VERSION")`): the MCP server, the command line and
    // the agent handshakes report the release, not the crate's own version.
    let pkg = std::fs::read_to_string("../package.json").expect("package.json");
    let version = pkg
        .lines()
        .find_map(|l| l.trim().strip_prefix("\"version\":"))
        .map(|v| v.trim().trim_end_matches(',').trim_matches('"').to_owned())
        .expect("a version in package.json");
    println!("cargo:rustc-env=BERYL_VERSION={version}");
    tauri_build::build()
}
