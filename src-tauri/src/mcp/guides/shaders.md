# Shaders

A shader layer is a material: `apply_ops` with `{"op":"set_material","ids":["<id>"],"material":{"kind":"shader","shader":"<preset>","colors":"#0b1020, #7c5cff, #00c2ff, #ffd166","speed":"30"}}`. The canvas draws it with WebGL2, screenshots and exports show the same pixels, and an exported HTML page plays it (the still stays as its poster, and reduced motion gets one frame). The one-file share shows the still.

## Presets

| Preset | What it is | Good for |
|---|---|---|
| `mesh` | Four colours blended across a slowly warping grid | Calm hero grounds, app backdrops |
| `aurora` | Soft bands of light over a dark ground | Dark pages, night themes, music |
| `noise` | A drifting cloud field in two or three colours | Quiet texture behind cards |
| `warp` | Domain-warped noise: marbled, liquid colour | Product launches, AI and creative tools |
| `waves` | Layered swells, one colour per band | Ocean, audio, calm brand moments |
| `metal` | Brushed streaks with a moving specular band | Hardware, premium, dark tech |
| `grain` | Film grain over a soft two-colour light | Editorial and photographic pages |
| `halftone` | Print dots sized by a slow field | Posters, zines, retro and print looks |
| `dither` | Ordered (Bayer) dither between two colours | Pixel, terminal and 1-bit looks |

`colors` takes 1 to 4 colours (c0 to c3); `speed` 0 to 100 (0 is still; 30 is the default pace).

## Custom GLSL

`"shader":"custom"` with `"glsl":"<fragment shader>"` (up to 16 KB). It compiles before the write is accepted: a broken shader comes back as `glsl line N: <message>`, counted in your own text. Three forms work:

- Beryl's: `void main(){ ... o = vec4(rgb, 1.0); }`, with `uv` (0 to 1 across the layer), `res` (its size in px), `t` (seconds) and `c0` to `c3` (the layer's colours).
- Shadertoy's: `void mainImage(out vec4 fragColor, in vec2 fragCoord)` with `iTime` and `iResolution`.
- ShaderPad's: a full `#version 300 es` shader with `u_time`, `u_resolution` and its own `out vec4`. `u_mouse` and `iMouse` are zero: a design has no pointer.

No textures: there is no `iChannel`. Keep it cheap (a few `fbm` octaves); it runs on every visible layer.

## Taste

- A shader is a ground, not the subject: text over it gets `"contrast":"on"`, and one shader per screen.
- Shaders belong on tech, gaming, software and creative pages; a bakery or a law firm gets a photograph.
- Pick colours from the page's palette, darkest first (c0 is usually the ground).
- Slow beats fast: speed 10 to 30. Motion that pulls the eye from the headline is a fault.
