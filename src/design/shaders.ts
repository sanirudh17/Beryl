// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Shader layers (D-030, D-165): Beryl's own WebGL2 renderer draws a layer's shader into an image
 * that becomes its background, so the canvas, screenshots and exports show the same pixels (the
 * still is the static fallback). Frames that are playing re-render a few times a second.
 */

const VERT = `#version 300 es
in vec2 p; out vec2 uv; void main(){ uv = p * 0.5 + 0.5; gl_Position = vec4(p, 0.0, 1.0); }`

const COMMON = `#version 300 es
precision highp float; in vec2 uv; out vec4 o; uniform float t; uniform vec2 res; uniform vec3 c0, c1, c2, c3;
float h(vec2 p){ return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float n(vec2 p){ vec2 i = floor(p), f = fract(p); vec2 u = f*f*(3.0-2.0*f);
  return mix(mix(h(i), h(i+vec2(1,0)), u.x), mix(h(i+vec2(0,1)), h(i+vec2(1,1)), u.x), u.y); }
float fbm(vec2 p){ float v = 0.0, a = 0.5; for (int k = 0; k < 5; k++){ v += a * n(p); p *= 2.02; a *= 0.5; } return v; }
`

const FRAG: Record<string, string> = {
  mesh: `${COMMON}
void main(){ vec2 q = uv; q.x *= res.x / res.y;
  vec2 w = vec2(fbm(q * 1.4 + t * 0.07), fbm(q * 1.4 - t * 0.05 + 3.1));
  vec2 m = clamp(uv + (w - 0.5) * 0.55, 0.0, 1.0);
  vec3 col = mix(mix(c0, c1, m.x), mix(c2, c3, m.x), m.y);
  o = vec4(col, 1.0); }`,
  aurora: `${COMMON}
void main(){ vec2 q = uv; float band = 0.0; vec3 col = c3 * 0.25;
  for (int k = 0; k < 3; k++){ float fk = float(k);
    float y = 0.35 + fk * 0.15 + 0.12 * sin(q.x * (3.0 + fk) + t * (0.3 + fk * 0.1) + fbm(q * 2.0 + fk));
    float d = exp(-pow((q.y - y) * (7.0 + fk * 2.0), 2.0));
    col += d * (fk < 0.5 ? c0 : fk < 1.5 ? c1 : c2) * 0.9; band += d; }
  o = vec4(col + fbm(q * 40.0) * 0.03, 1.0); }`,
  noise: `${COMMON}
void main(){ vec2 q = uv * vec2(res.x / res.y, 1.0) * 3.0;
  float v = fbm(q + vec2(t * 0.05, -t * 0.03) + fbm(q * 0.7));
  vec3 col = mix(c0, c1, smoothstep(0.25, 0.75, v));
  col = mix(col, c2, smoothstep(0.65, 0.9, v) * 0.6);
  o = vec4(col, 1.0); }`,
}

let gl: WebGL2RenderingContext | null = null
let canvas: HTMLCanvasElement | null = null
const programs = new Map<string, WebGLProgram>()

function rgb(c: string): [number, number, number] {
  const probe = document.createElement('canvas').getContext('2d')
  if (!probe) return [0.5, 0.5, 0.5]
  probe.fillStyle = '#000'
  probe.fillStyle = c
  probe.fillRect(0, 0, 1, 1)
  const d = probe.getImageData(0, 0, 1, 1).data
  return [(d[0] ?? 0) / 255, (d[1] ?? 0) / 255, (d[2] ?? 0) / 255]
}

function program(kind: string): WebGLProgram | null {
  if (!gl) return null
  const have = programs.get(kind)
  if (have) return have
  const src = FRAG[kind]
  if (!src) return null
  const sh = (type: number, s: string) => {
    const x = gl?.createShader(type)
    if (!x || !gl) return null
    gl.shaderSource(x, s)
    gl.compileShader(x)
    return gl.getShaderParameter(x, gl.COMPILE_STATUS) ? x : null
  }
  const v = sh(gl.VERTEX_SHADER, VERT)
  const f = sh(gl.FRAGMENT_SHADER, src)
  const p = gl.createProgram()
  if (!v || !f || !p) return null
  gl.attachShader(p, v)
  gl.attachShader(p, f)
  gl.bindAttribLocation(p, 0, 'p')
  gl.linkProgram(p)
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) return null
  programs.set(kind, p)
  return p
}

/** The CSS gradient used where WebGL2 is missing. */
export function shaderFallback(colors: string[]): string {
  return `linear-gradient(135deg, ${colors.join(', ')})`
}

/** Renders a shader layer at time `t` (seconds) as a JPEG data URL, or null without WebGL2. */
export function renderShader(kind: string, colors: string[], w: number, h: number, t: number): string | null {
  if (!canvas) {
    canvas = document.createElement('canvas')
    gl = canvas.getContext('webgl2', { preserveDrawingBuffer: true, antialias: false })
    if (gl) {
      const buf = gl.createBuffer()
      gl.bindBuffer(gl.ARRAY_BUFFER, buf)
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW)
      gl.enableVertexAttribArray(0)
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0)
    }
  }
  const p = program(kind)
  if (!gl || !p || !canvas) return null
  // Smooth fields: a small render, scaled up by the browser, looks the same.
  const s = Math.min(1, 360 / Math.max(w, h, 1))
  canvas.width = Math.max(2, Math.round(w * s))
  canvas.height = Math.max(2, Math.round(h * s))
  gl.viewport(0, 0, canvas.width, canvas.height)
  // biome-ignore lint/correctness/useHookAtTopLevel: WebGL's useProgram, not a React hook.
  gl.useProgram(p)
  const cs = [0, 1, 2, 3].map((i) => rgb(colors[i] ?? colors[colors.length - 1] ?? '#888'))
  for (const [i, c] of cs.entries()) gl.uniform3f(gl.getUniformLocation(p, `c${i}`), c[0], c[1], c[2])
  gl.uniform1f(gl.getUniformLocation(p, 't'), t)
  gl.uniform2f(gl.getUniformLocation(p, 'res'), canvas.width, canvas.height)
  gl.drawArrays(gl.TRIANGLES, 0, 3)
  return canvas.toDataURL('image/jpeg', 0.86)
}
