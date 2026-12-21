# Releasing Beryl

The steps for a release, in order. Steps 1 to 4 run on this machine; steps 5 and 6 need the repo
owner's GitHub login.

## Before you start

- The version lives in one place: `package.json`. `tauri.conf.json` reads it, the About screen
  shows it, and `scripts/release-mcpb.mjs` stamps it into `server.json`.
- The updater signing key is `%USERPROFILE%\.tauri\beryl.key` (no password); its public half is in
  `tauri.conf.json` under `plugins.updater.pubkey`. **Back the key up.** If it is lost, installed
  copies of Beryl can never update again, because every update must be signed with it.
- The checks are green, the same ones GitHub runs: `pnpm ci:local` (every push's CI: `pnpm check`,
  clippy with warnings as errors, `cargo test --workspace` and the committed bindings) and
  `pnpm ci:release` (the release checks: engine speed budgets, `cargo deny`, `pnpm e2e`), plus
  `pnpm evals` against a running app. Run them before pushing a tag: a push that skips them is
  what turned CI red before.

## 1. Bump the version

Edit `"version"` in `package.json` (for example `0.2.0`), and commit.

## 2. Build the signed installers

In Git Bash:

```
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/beryl.key)"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD=""
pnpm tauri build
```

This writes, under `target/release/bundle/`:

- `nsis/Beryl_<version>_x64-setup.exe` and its `.sig`
- `msi/Beryl_<version>_x64_en-US.msi` and its `.sig`

## 3. Build the MCP bundle

```
node scripts/release-mcpb.mjs
```

This writes `target/release/bundle/mcpb/beryl.mcpb` and puts its version and SHA-256 into
`server.json`, and the version into `plugin/.claude-plugin/plugin.json` (the Claude Code plugin). Commit both.

## 4. Write `latest.json`

The updater reads `https://github.com/sanirudh17/Beryl/releases/latest/download/latest.json`:

```json
{
  "version": "<version>",
  "notes": "What changed, in a line or two.",
  "pub_date": "<ISO-8601 time>",
  "platforms": {
    "windows-x86_64": {
      "signature": "<contents of Beryl_<version>_x64-setup.exe.sig>",
      "url": "https://github.com/sanirudh17/Beryl/releases/download/v<version>/Beryl_<version>_x64-setup.exe"
    }
  }
}
```

## 5. Publish the GitHub release

Create the tag `v<version>` and a release with these assets: the setup `.exe`, the `.msi`,
`latest.json` and `beryl.mcpb`. Once it is published, **Settings › About › Check for updates**
in an older Beryl finds it.

## 6. Publish to the MCP Registry

```
mcp-publisher login github
mcp-publisher publish
```

`server.json` names the server `io.github.sanirudh17/beryl`. The registry accepts that name only
from the GitHub account `sanirudh17`.
