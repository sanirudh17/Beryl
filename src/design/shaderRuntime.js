// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Beryl's shader runtime (D-030, D-165, D-197): the preset programs, custom GLSL wrapping, and a
 * tiny player for exported pages. Plain JavaScript on purpose: the editor imports it
 * (`shaders.ts`), and the HTML export and the MCP compile check embed the same file (with
 * `export` removed), so a shader looks the same on the canvas, in a check and on the web.
 */

export const VERT = `#version 300 es
in vec2 p; out vec2 uv; void main(){ uv = p * 0.5 + 0.5; gl_Position = vec4(p, 0.0, 1.0); }`

export const COMMON = `#version 300 es
precision highp float; in vec2 uv; out vec4 o; uniform float t; uniform vec2 res; uniform vec3 c0, c1, c2, c3;
float h(vec2 p){ return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float n(vec2 p){ vec2 i = floor(p), f = fract(p); vec2 u = f*f*(3.0-2.0*f);
  return mix(mix(h(i), h(i+vec2(1,0)), u.x), mix(h(i+vec2(0,1)), h(i+vec2(1,1)), u.x), u.y); }
float fbm(vec2 p){ float v = 0.0, a = 0.5; for (int k = 0; k < 5; k++){ v += a * n(p); p *= 2.02; a *= 0.5; } return v; }
`

export const FRAG = {
  mesh: `${COMMON}
void main(){ vec2 q = uv; q.x *= res.x / res.y;
  vec2 w = vec2(fbm(q * 1.4 + t * 0.07), fbm(q * 1.4 - t * 0.05 + 3.1));
  vec2 m = clamp(uv + (w - 0.5) * 0.55, 0.0, 1.0);
  vec3 col = mix(mix(c0, c1, m.x), mix(c2, c3, m.x), m.y);
  o = vec4(col, 1.0); }`,
  aurora: `${COMMON}
void main(){ vec2 q = uv; float band = 0.0; vec3 col = c0 * (0.75 + 0.35 * q.y);
  for (int k = 0; k < 3; k++){ float fk = float(k);
    float y = 0.35 + fk * 0.15 + 0.12 * sin(q.x * (3.0 + fk) + t * (0.3 + fk * 0.1) + fbm(q * 2.0 + fk));
    float d = exp(-pow((q.y - y) * (7.0 + fk * 2.0), 2.0));
    col += d * (fk < 0.5 ? c1 : fk < 1.5 ? c2 : c3) * 0.85; band += d; }
  o = vec4(col + fbm(q * 40.0) * 0.03, 1.0); }`,
  noise: `${COMMON}
void main(){ vec2 q = uv * vec2(res.x / res.y, 1.0) * 3.0;
  float v = fbm(q + vec2(t * 0.05, -t * 0.03) + fbm(q * 0.7));
  vec3 col = mix(c0, c1, smoothstep(0.25, 0.75, v));
  col = mix(col, c2, smoothstep(0.65, 0.9, v) * 0.6);
  o = vec4(col, 1.0); }`,
  // Film grain over a soft two-colour light: grain is per device pixel and moves at 24 fps.
  grain: `${COMMON}
void main(){ vec2 q = uv;
  float g = q.x * 0.55 + q.y * 0.45 + (fbm(q * 2.0 + t * 0.03) - 0.5) * 0.35;
  vec3 col = mix(c0, c1, smoothstep(0.0, 1.0, g));
  col = mix(col, c2, smoothstep(0.55, 1.0, fbm(q * 3.0 - t * 0.02)) * 0.35);
  col += (h(floor(uv * res) + floor(t * 24.0) * 7.31) - 0.5) * 0.1;
  o = vec4(col, 1.0); }`,
  // Layered swells, each band a colour, drifting at its own pace.
  waves: `${COMMON}
void main(){ vec2 q = uv; q.x *= res.x / res.y;
  vec3 col = mix(c0 * 0.55, c0, uv.y);
  for (int k = 0; k < 4; k++){ float fk = float(k);
    float y = 0.78 - fk * 0.17 + 0.05 * sin(q.x * (2.2 + fk * 0.8) + t * (0.35 + fk * 0.12) + fk * 1.7)
      + 0.02 * sin(q.x * 7.0 - t * 0.6 + fk);
    float m = 1.0 - smoothstep(-0.004, 0.004, uv.y - y);
    // Each swell nearly covers the one behind (mixing them muddies the colours); nearer is lighter,
    // with a soft lit crest.
    vec3 band = fk < 0.5 ? c1 : fk < 1.5 ? c2 : fk < 2.5 ? c3 : mix(c1, c2, 0.5);
    col = mix(col, band * (0.62 + 0.1 * fk), m * 0.94);
    col += band * 0.22 * exp(-pow((uv.y - y) * 120.0, 2.0)); }
  o = vec4(col, 1.0); }`,
  // Ordered (Bayer 4×4) dither between two colours, on 2 px cells, over a drifting field.
  dither: `${COMMON}
float bayer(vec2 p){ int i = int(mod(p.x, 4.0)) + int(mod(p.y, 4.0)) * 4;
  float m[16] = float[16](0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.);
  return (m[i] + 0.5) / 16.0; }
void main(){ vec2 px = floor(uv * res / 2.0);
  vec2 q = uv * vec2(res.x / res.y, 1.0) * 2.0;
  float v = fbm(q + vec2(t * 0.04, t * 0.02)) * 0.95 + uv.y * 0.3 - 0.15;
  o = vec4(v > bayer(px) ? c1 : c0, 1.0); }`,
  // A print halftone: dots on a grid, sized by a slow field, coloured across.
  halftone: `${COMMON}
void main(){ float cell = max(7.0, res.y / 36.0); vec2 p = uv * res;
  vec2 g = floor(p / cell); vec2 f = fract(p / cell) - 0.5;
  vec2 cu = (g + 0.5) * cell / res;
  float v = fbm(cu * vec2(res.x / res.y, 1.0) * 2.4 + t * 0.05);
  float r = 0.52 * sqrt(clamp(v * 1.15, 0.0, 1.0));
  float m = 1.0 - smoothstep(r - 1.5 / cell, r, length(f));
  o = vec4(mix(c0, mix(c1, c2, cu.x), m), 1.0); }`,
  // Brushed metal: fine streaks and a moving specular band.
  metal: `${COMMON}
void main(){ vec2 q = uv;
  float streak = n(vec2(q.x * 2.0, q.y * 220.0)) * 0.5 + n(vec2(q.x * 6.0, q.y * 640.0)) * 0.25;
  float band = 0.5 + 0.5 * sin((q.y * 1.3 + q.x * 0.5) * 6.2831 + t * 0.4 + fbm(q * 1.5) * 2.0);
  vec3 col = mix(c0, c1, smoothstep(0.1, 0.9, band));
  col = mix(col, c2, pow(band, 8.0) * 0.8);
  o = vec4(col * (0.84 + 0.3 * streak), 1.0); }`,
  // Domain-warped noise: marbled, liquid colour.
  warp: `${COMMON}
void main(){ vec2 q = uv * vec2(res.x / res.y, 1.0) * 1.6;
  vec2 a = vec2(fbm(q + t * 0.04), fbm(q + vec2(5.2, 1.3) - t * 0.03));
  vec2 b = vec2(fbm(q + 3.0 * a + vec2(1.7, 9.2) + t * 0.05), fbm(q + 3.0 * a + vec2(8.3, 2.8)));
  float v = fbm(q + 3.0 * b);
  vec3 col = mix(c0, c1, smoothstep(0.12, 0.9, v * v * 2.2));
  col = mix(col, c2, clamp(length(a) * 0.9, 0.0, 1.0) * 0.5);
  col = mix(col, c3, clamp(b.x * b.x, 0.0, 1.0) * 0.3);
  o = vec4(col * (0.7 + 0.45 * v), 1.0); }`,
}

/** Custom GLSL accepts a `void main()` writing `o` (or its own `out vec4`), or Shadertoy's
 * `mainImage(out vec4, in vec2)`. ShaderPad's and Shadertoy's uniforms map onto Beryl's:
 * `u_time`/`iTime` is `t`, `u_resolution`/`iResolution` is `res`, `u_mouse`/`iMouse` is zero,
 * and `c0`–`c3` are the layer's colours. `offset` is how many lines come before the user's. */
export function customSource(glsl) {
  let body = String(glsl)
    .replace(/^\s*#version[^\n]*\n?/m, '')
    .replace(/^\s*precision\s+\w+\s+float\s*;[^\n]*$/gm, '')
    .replace(
      /^\s*uniform\s+\w+\s+(u_time|u_resolution|u_mouse|iTime|iResolution|iMouse|t|res|c0|c1|c2|c3)\s*;[^\n]*$/gm,
      '',
    )
    .replace(/\bgl_FragColor\b/g, 'o')
    .replace(/\btexture2D\b/g, 'texture')
  // The output on its own line: a `#define` takes the rest of its line with it.
  let out = 'out vec4 o;'
  const own = body.match(/^\s*out\s+vec4\s+(\w+)\s*;[^\n]*$/m)
  if (own) {
    body = body.replace(own[0], '')
    out = `out vec4 ${own[1]};\n#define o ${own[1]}`
  }
  const head = `#version 300 es
precision highp float; in vec2 uv; uniform float t; uniform vec2 res; uniform vec3 c0, c1, c2, c3;
${out}
#define u_time t
#define iTime t
#define u_resolution res
#define iResolution vec3(res, 1.0)
#define u_mouse vec2(0.0)
#define iMouse vec4(0.0)
`
  const tail = /\bmainImage\s*\(/.test(body) ? '\nvoid main(){ mainImage(o, uv * res); }\n' : '\n'
  return { src: head + body + tail, offset: head.split('\n').length - 1 }
}

/** Compiles and links a fragment program. A failure names the line in the fragment source. */
export function makeProgram(gl, frag) {
  const sh = (type, s) => {
    const x = gl.createShader(type)
    gl.shaderSource(x, s)
    gl.compileShader(x)
    return x
  }
  const v = sh(gl.VERTEX_SHADER, VERT)
  const f = sh(gl.FRAGMENT_SHADER, frag)
  if (!gl.getShaderParameter(f, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(f) || 'the shader did not compile'
    const m = log.match(/ERROR:\s*\d+:(\d+):\s*(.*)/)
    return { error: (m ? m[2] : log).trim(), line: m ? Number(m[1]) : 0 }
  }
  const p = gl.createProgram()
  gl.attachShader(p, v)
  gl.attachShader(p, f)
  gl.bindAttribLocation(p, 0, 'p')
  gl.linkProgram(p)
  if (!gl.getProgramParameter(p, gl.LINK_STATUS))
    return { error: (gl.getProgramInfoLog(p) || 'the shader did not link').trim(), line: 0 }
  return { program: p }
}

/** A custom shader's check: `{ ok: true }`, or the error with its line in the user's GLSL. */
export function checkCustom(gl, glsl) {
  if (!String(glsl).trim()) return { ok: false, line: 0, message: 'the GLSL is empty' }
  const { src, offset } = customSource(glsl)
  const r = makeProgram(gl, src)
  if (r.program) return { ok: true }
  return { ok: false, line: r.line ? Math.max(1, r.line - offset) : 0, message: r.error }
}

/** Parsed colours. Reading a pixel back stalls the GPU, so each colour is parsed once (D-203). */
const RGB = new Map()
let probe = null

/** A CSS colour as 0–1 RGB. Hex is read directly; anything else (oklch, names) via a 1×1 canvas. */
export function rgb(c) {
  const key = String(c).trim()
  const hit = RGB.get(key)
  if (hit) return hit
  let out = [0.5, 0.5, 0.5]
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6})(?:[0-9a-f]{2})?$/i.exec(key)
  if (m) {
    const h = m[1].length === 3 ? m[1].replace(/./g, '$&$&') : m[1]
    out = [0, 2, 4].map((i) => Number.parseInt(h.slice(i, i + 2), 16) / 255)
  } else {
    probe = probe || document.createElement('canvas').getContext('2d', { willReadFrequently: true })
    if (probe) {
      probe.fillStyle = '#000'
      probe.fillStyle = key
      probe.fillRect(0, 0, 1, 1)
      const d = probe.getImageData(0, 0, 1, 1).data
      out = [d[0] / 255, d[1] / 255, d[2] / 255]
    }
  }
  if (RGB.size > 256) RGB.clear()
  RGB.set(key, out)
  return out
}

/** One draw of a program into the current viewport. */
export function draw(gl, p, colors, w, h, t) {
  // biome-ignore lint/correctness/useHookAtTopLevel: WebGL's useProgram, not a React hook.
  gl.useProgram(p)
  for (let i = 0; i < 4; i++) {
    const c = rgb(colors[i] ?? colors[colors.length - 1] ?? '#888')
    gl.uniform3f(gl.getUniformLocation(p, `c${i}`), c[0], c[1], c[2])
  }
  gl.uniform1f(gl.getUniformLocation(p, 't'), t)
  gl.uniform2f(gl.getUniformLocation(p, 'res'), w, h)
  gl.drawArrays(gl.TRIANGLES, 0, 3)
}

export function fullScreenTriangle(gl) {
  const buf = gl.createBuffer()
  gl.bindBuffer(gl.ARRAY_BUFFER, buf)
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
  gl.enableVertexAttribArray(0)
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
}

/**
 * The exported page's player: a `<canvas data-shader>` behind each shader layer's content, the
 * still background staying as the poster (and the fallback without WebGL2). Plays only while on
 * screen; one frame under reduced motion.
 */
export function boot(layers, opts = {}) {
  // `doc`: the document to draw into (a screenshot's frame lives in an iframe). `still`: one frame
  // at the layer's seed, drawn now, as Beryl's screenshots and pictures show it.
  const doc = opts.doc || document
  const still = opts.still || matchMedia('(prefers-reduced-motion: reduce)').matches
  for (const L of layers) {
    const el = doc.querySelector(L.sel)
    if (!el) continue
    const cv = doc.createElement('canvas')
    cv.setAttribute('data-shader', L.shader)
    cv.setAttribute('aria-hidden', 'true')
    cv.style.cssText =
      'position:absolute;inset:0;width:100%;height:100%;z-index:-1;border-radius:inherit;pointer-events:none'
    const gl = cv.getContext('webgl2', {
      antialias: false,
      premultipliedAlpha: false,
      preserveDrawingBuffer: !!opts.still,
    })
    if (!gl) continue
    fullScreenTriangle(gl)
    const r = makeProgram(gl, L.shader === 'custom' ? customSource(L.glsl || '').src : FRAG[L.shader] || FRAG.mesh)
    if (!r.program) continue
    if (doc.defaultView.getComputedStyle(el).position === 'static') el.style.position = 'relative'
    el.style.isolation = 'isolate'
    el.prepend(cv)
    const sharp = L.shader === 'grain' || L.shader === 'dither' || L.shader === 'halftone'
    const t0 = performance.now()
    const dpr = doc.defaultView.devicePixelRatio || 1
    const frame = (now) => {
      const box = el.getBoundingClientRect()
      const s = Math.min(sharp ? dpr : 1, (sharp ? 1600 : 480) / Math.max(box.width, box.height, 1))
      const w = Math.max(2, Math.round(box.width * s))
      const h = Math.max(2, Math.round(box.height * s))
      if (cv.width !== w || cv.height !== h) {
        cv.width = w
        cv.height = h
      }
      gl.viewport(0, 0, w, h)
      draw(gl, r.program, L.colors, w, h, ((now - t0) / 1000) * (L.speed / 30) + (L.seed || 0))
    }
    if (opts.still) {
      // A picture: the still becomes a plain image (any capture shows it at once) and the GL
      // context goes, so a frame with many shader layers never runs out of contexts.
      frame(t0)
      const img = doc.createElement('img')
      img.src = cv.toDataURL()
      img.alt = ''
      img.setAttribute('data-shader', L.shader)
      img.style.cssText = `${cv.style.cssText};object-fit:fill`
      cv.replaceWith(img)
      gl.getExtension('WEBGL_lose_context')?.loseContext()
    } else if (still || !(L.speed > 0)) frame(t0)
    else {
      let visible = true
      new IntersectionObserver((e) => {
        visible = e[0].isIntersecting
      }).observe(el)
      const loop = (now) => {
        if (visible) frame(now)
        requestAnimationFrame(loop)
      }
      requestAnimationFrame(loop)
    }
  }
}
