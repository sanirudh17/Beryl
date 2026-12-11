// SPDX-License-Identifier: AGPL-3.0-only
/** Types for `shaderRuntime.js` (plain JavaScript so exports and the MCP check can embed it). */

export const VERT: string
export const COMMON: string
export const FRAG: Record<string, string>
export function customSource(glsl: string): { src: string; offset: number }
export function makeProgram(
  gl: WebGL2RenderingContext,
  frag: string,
): { program: WebGLProgram; error?: undefined; line?: undefined } | { program?: undefined; error: string; line: number }
export function checkCustom(
  gl: WebGL2RenderingContext,
  glsl: string,
): { ok: true } | { ok: false; line: number; message: string }
export function rgb(c: string): [number, number, number]
export function draw(
  gl: WebGL2RenderingContext,
  p: WebGLProgram,
  colors: string[],
  w: number,
  h: number,
  t: number,
): void
export function fullScreenTriangle(gl: WebGL2RenderingContext): void
export type ShaderLayer = { sel: string; shader: string; colors: string[]; speed: number; seed?: number; glsl?: string }
export function boot(layers: ShaderLayer[], opts?: { doc?: Document; still?: boolean }): void
