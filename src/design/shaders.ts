// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Shader layers (D-030, D-165, D-197): Beryl's own WebGL2 renderer draws a layer's shader into an
 * image that becomes its background, so the canvas, screenshots and exports show the same pixels
 * (the still is the static fallback). Frames that are playing re-render a few times a second.
 * The programs and the custom-GLSL wrapping live in `shaderRuntime.js`, shared with exports.
 */

import { checkCustom, customSource, draw, FRAG, fullScreenTriangle, makeProgram } from './shaderRuntime.js'

/** The presets' programs, by name (material.rs SHADERS lists the same names). */
export const SHADER_PROGRAMS: Readonly<Record<string, string>> = FRAG

/** Presets whose pixels are the point (grain, dots, dither): rendered at full size, not scaled up. */
const SHARP = new Set(['grain', 'dither', 'halftone'])

let gl: WebGL2RenderingContext | null = null
let canvas: HTMLCanvasElement | null = null
const programs = new Map<string, WebGLProgram | null>()

function context(): WebGL2RenderingContext | null {
  if (!canvas) {
    canvas = document.createElement('canvas')
    gl = canvas.getContext('webgl2', { preserveDrawingBuffer: true, antialias: false })
    if (gl) fullScreenTriangle(gl)
  }
  return gl
}

function program(kind: string, glsl?: string): WebGLProgram | null {
  const g = context()
  if (!g) return null
  const key = kind === 'custom' ? `custom:${glsl ?? ''}` : kind
  if (programs.has(key)) return programs.get(key) ?? null
  const src = kind === 'custom' ? customSource(glsl ?? '').src : FRAG[kind]
  const p = src ? (makeProgram(g, src).program ?? null) : null
  // Custom programs are keyed by their text: keep the cache from growing while someone types.
  if (kind === 'custom' && programs.size > 48) {
    for (const k of programs.keys()) if (k.startsWith('custom:')) programs.delete(k)
  }
  programs.set(key, p)
  return p
}

export type ShaderCheck = { ok: true } | { ok: false; line: number; message: string }

/** Compiles custom GLSL as a layer would run it; a failure names the line in the user's text.
 * Without WebGL2 (tests, old GPUs) nothing can be checked, so it passes. */
export function compileCustom(glsl: string): ShaderCheck {
  const g = context()
  if (!g) return { ok: true }
  return checkCustom(g, glsl) as ShaderCheck
}

/** The CSS gradient used where WebGL2 is missing. */
export function shaderFallback(colors: string[]): string {
  return `linear-gradient(135deg, ${colors.join(', ')})`
}

/** Renders a shader layer at time `t` (seconds) as a JPEG data URL, or null without WebGL2. */
export function renderShader(
  kind: string,
  colors: string[],
  w: number,
  h: number,
  t: number,
  glsl?: string,
): string | null {
  const p = program(kind, glsl)
  if (!gl || !p || !canvas) return null
  // Smooth fields: a small render, scaled up by the browser, looks the same. Sharp ones keep
  // their pixels (up to 1600 px).
  const s = Math.min(1, (SHARP.has(kind) || kind === 'custom' ? 1600 : 360) / Math.max(w, h, 1))
  canvas.width = Math.max(2, Math.round(w * s))
  canvas.height = Math.max(2, Math.round(h * s))
  gl.viewport(0, 0, canvas.width, canvas.height)
  draw(gl, p, colors, canvas.width, canvas.height, t)
  return canvas.toDataURL('image/jpeg', 0.86)
}
