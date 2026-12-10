# Platform guidelines on the Beryl canvas

These platform packs are written for code (Compose, SwiftUI, AppKit, HTML). On the canvas, take
their numbers, hierarchy and patterns and draw them as HTML in frames:

- Android (Material 3): frames 412×917 (compact phone), 840×1280 (medium, foldable or tablet
  portrait), 1280×800 (expanded). 1 dp = 1 px in the frame. Roboto Flex or the brief's font.
- iPhone: 393×852 (402×874 for the larger models), status bar from `canvas_guide("mobile-status-bar")`.
- macOS: a window frame at its real size (1280×800 is a good default) with traffic lights at
  12 px, a 52 px unified toolbar and a 220–260 px sidebar; SF Pro / -apple-system.
- Web: 1440 desktop, then 1024, 768 and 390 frames (see `website` for site structure).
- Code samples are there for exact values (sizes, roles, ramps): read them for numbers and never
  paste Kotlin or Swift into a frame.

---

