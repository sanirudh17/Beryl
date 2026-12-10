# Windows 11 (Fluent 2) apps

## Frames and type
- Window frames at real size: 1280×800 default, 1024×768 minimum check. 1 epx = 1 px.
- Segoe UI Variable (fallback "Segoe UI", system-ui). Type ramp: Caption 12/16, Body 14/20,
  Body Strong 14/20 semibold, Body Large 18/24, Subtitle 20/28 semibold, Title 28/36 semibold,
  Title Large 40/52 semibold, Display 68/92 semibold. Sentence case everywhere.

## Layout
- 4 px grid. 8 px between related controls, 12 px between a control and its label group,
  16–24 px page padding (24 px on wide windows), 36–40 px between page sections.
- Title bar 32 px (48 px when it holds tabs or a search box); caption buttons 46×32 at the right.
- NavigationView: left pane 320 px open, 48 px compact; items 40 px tall with a 3×16 px accent
  pill on the selected item. Tabs: 32 px tall, 8 px top corners.
- Settings pages: cards ("settings cards") 64–68 px tall, 4 px radius, 1 px stroke, 4 px gap
  between cards in a group, header 14 px semibold above each group.

## Shape, material, depth
- Corner radius 4 px on controls (buttons, inputs, list items), 8 px on top-level surfaces
  (cards in content, dialogs, flyouts, windows). Never mix other radii.
- Mica for the window background (a tinted, desktop-aware ground: in a design, a soft
  #F3F3F3 light / #202020 dark), Acrylic only for transient surfaces (menus, flyouts) as
  backdrop blur 30 px with a light noise tint. Layer cards over Mica with a 1 px
  rgba(0,0,0,.06) light / rgba(255,255,255,.06) dark stroke.
- Elevation by shadow + stroke: cards 2 px blur, flyouts 8 px offset 16 px blur, dialogs 32 px
  offset 64 px blur, at low opacity (14–26%).

## Controls
- Buttons and inputs 32 px tall, 12 px side padding; accent button for the one primary action.
  Text boxes have a 1 px bottom accent line on focus.
- Focus: a 2 px outer (black/white) and 1 px inner ring with 1 px spacing, always visible on
  keyboard focus. Targets at least 32×32 (40×40 for touch-first apps).
- Icons: Segoe Fluent Icons style, 16 px in controls, 20 px in navigation, 1 px stroke look.
- Accent colour follows the user's system accent; design with #0067C0 light / #4CC2FF dark.

## Behaviour
- Dialogs: title 20 px semibold, body 14 px, buttons right-aligned, primary first in reading order
  ("Save", "Don't save", "Cancel"). Keyboard: Ctrl shortcuts shown in menus, F6 between panes,
  Alt for access keys, Esc closes.
- Support light, dark and high contrast; never put meaning in colour alone.
