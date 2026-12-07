# Taste: what Beryl adopts, and where it departs

Measured with `extract-taste` on 2026-12-06. Canvases (study only, git-ignored): `_refs/taste/paper/`, `_refs/taste/doop/`, `_refs/taste/zeron/`. No source fonts, images or branding are copied.

## Paper (paper.design)

- **Adopt — type behaviour.** A light display weight (Matter 360 at 48/48, −0.02em) and tool labels at 12/16 with +0.015em tracking. Beryl's labels take the same positive micro-tracking (+0.2px at 11 px) and its dialog and display titles take the slight negative tracking.
- **Adopt — hairlines over shadows on dark.** 1px `#222` lines and blue-black panels (`#0b0f15`), never drop shadows on dark. This matches BUILD's "on dark, borders replace shadows".
- **Adopt — motion.** Hovers are opacity only at 150ms. Entrances use opacity + 4px rise + 2px blur over 600ms `cubic-bezier(.16,1,.3,1)`. Beryl uses the same entrance, shortened to ≤200ms, for layers an agent creates (98%→100% scale instead of the blur).
- **Differ.** Paper's whole UI sits on near-black with warm-paper ink; Beryl is neutral grey with a cool Cobalt accent and must read equally well in light. Paper's 5 px control radius is too tight beside Beryl's 8 px controls and 14 px islands.

## Doop (editor)

- **Adopt — rhythm and density.** Floating white islands on a pale dotted stage, 8 px apart, radius 14. A 1px ring at ≈6% plus a soft drop instead of borders. Rows are 7 px radius, controls 8. This is BUILD §12 almost verbatim, and Doop's own `DESIGN.md` confirms the ladder 4/7/8/10/12/14.
- **Adopt — one ink primary per screen** (Connect AI). The accent is reserved for selection, focus and live state. Agent cursors carry a name flag shaped `999px 999px 999px 4px`.
- **Adopt — type weights.** 400 text, 500 labels and buttons, 600 only for panel, card and dialog titles; nothing heavier; sentence case everywhere.
- **Differ.** Doop sets chrome in Inter at 12.5 px; Beryl uses Geist at 13/18 body and 11/14 labels (the skills flag Inter as the default AI look). Doop's icon stroke is 1.15; Beryl uses 1.5 at 16 px, per BUILD. Beryl adds a Glass appearance, which Doop lacks.

## Zeron (desktop)

- **Adopt — restraint.** Neutral greys, no accent in the chrome at rest, and roughly 10× more empty space than chrome on the composer screen. Selectors are text plus a chevron, never boxed. Send is a small ink disc.
- **Adopt — glass that earns it.** One frosted surface (≈78% white, blur ≈24px, a 1px top inner highlight) floating over imagery. Beryl's Glass appearance uses the same recipe for chrome (`--glass-base` 62%/68%, blur 20 px, saturate 110%), and islands over the canvas stay 90% opaque.
- **Adopt — the agent dock's calm.** One composer, a model and effort line inside it, and a single status pill for background activity ("N agent updates").
- **Differ.** Zeron's wallpaper carries all the colour. Beryl's canvas must stay colour-accurate, so glass is chrome-only and never sits over frames.

## Monocode (desktop)

- **Adopt — quiet chrome.** Hairlines at ink 7%, no borders around groups, selection as a 10% fill at radius 8; inactive tabs drop to 65% ink. Beryl's title bar takes the unboxed search and the dimmed tabs; the home screen takes the two-line card label (title, then meta in soft ink).
- **Differ.** Monocode tints its chrome with the wallpaper; Beryl stays neutral so the canvas reads true.

## Beryl's own line

- **Rhythm:** 4 px grid, rows 28/32, inspector fields 28 tall, islands 8 px apart.
- **Hairlines:** `--hairline` ring plus a soft 24 px drop in light; borders only in dark.
- **Type:** Geist 13/18 body, 11/14 labels (500, +0.2px), Geist Mono tabular figures for every number.
- **Motion:** 120–200 ms `cubic-bezier(0.22,1,0.36,1)`; agent-created layers fade and scale in (98%→100%); reduced motion respected.
- **Colour:** grey ramp plus Cobalt (`#2068CB` / `#58A2F2`), with primary buttons in inverted ink.
- **Deliberately different from all three:** a Solid/Glass toggle, three chrome tones (Neutral, Cool, Warm), and accent presets with a contrast-guaranteed custom hue. Each reference ships one fixed look.
