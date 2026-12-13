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

/** Renders a shader layer at time `t` (seconds) as a JPEG data URL, or null without WebGL2.
 * The same layer at the same size and time comes from a small cache. */
export function renderShader(
  kind: string,
  colors: string[],
  w: number,
  h: number,
  t: number,
  glsl?: string,
): string | null {
  const key = `${kind}|${colors.join()}|${Math.round(w)}x${Math.round(h)}|${t.toFixed(3)}|${glsl ?? ''}`
  const hit = rendered.get(key)
  if (hit) {
    // Most recent last, so the oldest goes first when the cache is full.
    rendered.delete(key)
    rendered.set(key, hit)
    return hit
  }
  const p = program(kind, glsl)
  if (!gl || !p || !canvas) return null
  // Smooth fields: a small render, scaled up by the browser, looks the same. Sharp ones keep
  // their pixels (up to 1600 px).
  const s = Math.min(1, (SHARP.has(kind) || kind === 'custom' ? 1600 : 360) / Math.max(w, h, 1))
  canvas.width = Math.max(2, Math.round(w * s))
  canvas.height = Math.max(2, Math.round(h * s))
  gl.viewport(0, 0, canvas.width, canvas.height)
  draw(gl, p, colors, canvas.width, canvas.height, t)
  const url = canvas.toDataURL('image/jpeg', 0.86)
  rendered.set(key, url)
  if (rendered.size > RENDERED_MAX) rendered.delete(rendered.keys().next().value as string)
  return url
}

/**
 * The last shader pictures drawn (D-204). A page that opens again (a tab switch, Home and back)
 * asks for the same pictures; drawing and encoding them again held the switch for 100 ms or more.
 */
const rendered = new Map<string, string>()
const RENDERED_MAX = 32

/**
 * Playing shaders (D-203): drawn on their own GL context to an ImageBitmap that goes to the frame
 * without a copy, so a selected frame's shaders move at display rate with no JPEG encode on the
 * main thread and no decode or CSS reparse in the frame.
 */
let live: { canvas: OffscreenCanvas; gl: WebGL2RenderingContext; programs: Map<string, WebGLProgram | null> } | null =
  null

export function renderShaderBitmap(
  kind: string,
  colors: string[],
  w: number,
  h: number,
  t: number,
  glsl?: string,
): ImageBitmap | null {
  if (typeof OffscreenCanvas === 'undefined') return null
  if (!live) {
    const canvas = new OffscreenCanvas(2, 2)
    const g = canvas.getContext('webgl2', { antialias: false, premultipliedAlpha: false })
    if (!g) return null
    fullScreenTriangle(g)
    live = { canvas, gl: g, programs: new Map() }
  }
  const key = kind === 'custom' ? `custom:${glsl ?? ''}` : kind
  let p = live.programs.get(key)
  if (p === undefined) {
    const src = kind === 'custom' ? customSource(glsl ?? '').src : FRAG[kind]
    p = src ? (makeProgram(live.gl, src).program ?? null) : null
    if (kind === 'custom' && live.programs.size > 48) {
      for (const k of live.programs.keys()) if (k.startsWith('custom:')) live.programs.delete(k)
    }
    live.programs.set(key, p)
  }
  if (!p) return null
  const s = Math.min(1, (SHARP.has(kind) || kind === 'custom' ? 1600 : 360) / Math.max(w, h, 1))
  live.canvas.width = Math.max(2, Math.round(w * s))
  live.canvas.height = Math.max(2, Math.round(h * s))
  live.gl.viewport(0, 0, live.canvas.width, live.canvas.height)
  draw(live.gl, p, colors, live.canvas.width, live.canvas.height, t)
  return live.canvas.transferToImageBitmap()
}
