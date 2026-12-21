# Product

<!-- impeccable:product-schema 1 -->

> Every fact below comes from `docs/BUILD.md`, the user's own specification (2026-12-06). Nothing here is invented; open questions are marked.

## Platform

web

(A Tauri 2 desktop app whose UI is a React webview: WebView2 on Windows 10/11 first, macOS later. Design language is Beryl's own, not native Fluent or AppKit.)

## Stack

Fixed by the brief: Tauri 2 + Rust core (single source of truth), React 19 + TypeScript strict + Vite, Tailwind v4 driven by Beryl's tokens, Radix/Base UI primitives restyled, zustand, bundled Geist and Geist Mono.

## Users

The author and people like them: designers and design-minded engineers who direct coding agents (Claude Code, Codex, OpenCode, Pi, Grok Build, Antigravity) to design pages, screens and frames, watch the design form layer by layer, then take over and edit by hand. Several agents and several people can work on one canvas.

## Product Purpose

A local-first Windows design canvas where agents design in real HTML/CSS frames and the user edits anything by hand, then exports to PNG/PDF/SVG/code or pushes back to a linked repo. Success: agents are fast and exact, every turn is reviewable and undoable, and the canvas stays calm and precise enough to compete with Paper, Doop and Zeron.

## Positioning

- No account, no cloud, no API keys: models are reached only through the user's own installed, signed-in agents (ACP or Direct) or external agents over MCP.
- Frames are real HTML/CSS, so what the agent writes is exactly what is seen and exported.
- Four headline gaps it must beat: Figma import that works, real liquid glass materials, a review layer better than Claude's and Cursor's comments, and visual per-change review of every agent turn.

## Operating Context

Projects are `<Name>.beryl/` folders (SQLite + assets + exports) that can live inside a git repo. The user works across tabs and projects, with agents running in background tabs, a task board, threads per project, and peer-to-peer multiplayer (LAN or WebRTC via a self-hostable relay).

## Capabilities and Constraints

- AGPL-3.0-only; SPDX header on every source file; NOTICE crediting every ported file.
- Offline except agents' own model calls and clearly labelled keyless online features (asset search, website import, internet multiplayer).
- Windows 10/11 at 100/125/150/200% scaling; light and dark; Solid and Glass appearance, Solid on first launch.
- Latency budgets checked before every release with `pnpm ci:release` (section 7 of BUILD.md).

## Brand Commitments

- Name: Beryl. Sibling apps: Onyx, Glint, Carbon, Ember (same family: Tauri + Rust, local-first).
- Neutral greys, one restrained accent (Cobalt by default; Beryl aquamarine is a preset). Primary buttons are inverted ink.
- Geist / Geist Mono. Lucide or Phosphor 16 px icons at 1.5 px stroke. No emoji in the UI.
- The design is the hero; the chrome recedes.

## Evidence on Hand

- Taste studies of Paper, Doop and Zeron in `_refs/taste/` (git-ignored, study only).
- No customers, testimonials, benchmarks or pricing exist; never fabricate them.

## Product Principles

1. The user's edits always win; every agent turn can be undone.
2. One writer: the Rust core owns the document; the webview only views and measures.
3. Small visible steps: agents build one visual group per write so the user watches the design form.
4. Honest reporting: nothing is dropped silently (sanitizer `dropped`, Figma import report).
5. Local-first and keyless by construction, not by setting.

## Accessibility & Inclusion

WCAG AA contrast for every token pair, full keyboard navigation with visible focus, screen-reader labels, reduced motion respected, minimum text 11 px.
