// SPDX-License-Identifier: AGPL-3.0-only
import { readFileSync } from 'node:fs'
import { expect, type Page, test } from '@playwright/test'

/**
 * Shader layers (D-197) in real WebGL2: every preset compiles and draws, custom GLSL names the
 * line of its error, and the exported page's player puts a playing canvas behind a layer. The
 * runtime is the same file the editor imports and the export embeds (with `export` removed).
 */
const RUNTIME = readFileSync(new URL('../src/design/shaderRuntime.js', import.meta.url), 'utf8')
  .replace(/\nexport function /g, '\nfunction ')
  .replace(/\nexport const /g, '\nconst ')

async function withRuntime(page: Page, body = '') {
  await page.setContent(`<!doctype html><html><body style="margin:0">${body}</body></html>`)
  await page.addScriptTag({
    content: `${RUNTIME}\nwindow.__rt = { FRAG, checkCustom, makeProgram, boot, draw, fullScreenTriangle }`,
  })
}

test('every preset compiles and draws something other than one flat colour', async ({ page }) => {
  await withRuntime(page)
  const results = await page.evaluate(() => {
    const rt = (window as unknown as { __rt: Record<string, never> }).__rt as unknown as {
      FRAG: Record<string, string>
      makeProgram: (gl: WebGL2RenderingContext, s: string) => { program?: WebGLProgram; error?: string }
      draw: (gl: WebGL2RenderingContext, p: WebGLProgram, c: string[], w: number, h: number, t: number) => void
      fullScreenTriangle: (gl: WebGL2RenderingContext) => void
    }
    const cv = document.createElement('canvas')
    cv.width = 160
    cv.height = 100
    const gl = cv.getContext('webgl2', { preserveDrawingBuffer: true })
    if (!gl) return { none: 'no webgl2' }
    rt.fullScreenTriangle(gl)
    gl.viewport(0, 0, 160, 100)
    const out: Record<string, string> = {}
    for (const [name, src] of Object.entries(rt.FRAG)) {
      const r = rt.makeProgram(gl, src)
      if (!r.program) {
        out[name] = `error: ${r.error}`
        continue
      }
      rt.draw(gl, r.program, ['#0b1020', '#7c5cff', '#00c2ff', '#ffd166'], 160, 100, 1.5)
      const px = new Uint8Array(160 * 100 * 4)
      gl.readPixels(0, 0, 160, 100, gl.RGBA, gl.UNSIGNED_BYTE, px)
      const seen = new Set<number>()
      for (let i = 0; i < px.length; i += 4 * 37)
        seen.add(((px[i] ?? 0) >> 3) * 1024 + ((px[i + 1] ?? 0) >> 3) * 32 + ((px[i + 2] ?? 0) >> 3))
      // Dither is two colours by design; every other preset is a field of many.
      out[name] = (name === 'dither' ? seen.size === 2 : seen.size > 4) ? 'ok' : `flat (${seen.size} colours)`
    }
    return out
  })
  expect(Object.keys(results).length).toBeGreaterThanOrEqual(9)
  for (const [name, r] of Object.entries(results)) expect(r, name).toBe('ok')
})

test('custom GLSL: a working shader passes in every accepted form, a broken one names its line', async ({ page }) => {
  await withRuntime(page)
  const r = await page.evaluate(() => {
    const rt = (window as unknown as { __rt: { checkCustom: (gl: WebGL2RenderingContext, s: string) => unknown } }).__rt
    const gl = document.createElement('canvas').getContext('webgl2') as WebGL2RenderingContext
    return {
      plain: rt.checkCustom(gl, 'void main() {\n  o = vec4(c0 * uv.x, 1.0);\n}'),
      shadertoy: rt.checkCustom(
        gl,
        'void mainImage(out vec4 fragColor, in vec2 fragCoord) {\n  vec2 q = fragCoord / iResolution.xy;\n  fragColor = vec4(q, 0.5 + 0.5 * sin(iTime), 1.0);\n}',
      ),
      shaderpad: rt.checkCustom(
        gl,
        '#version 300 es\nprecision highp float;\nuniform float u_time;\nuniform vec2 u_resolution;\nout vec4 outColor;\nvoid main() {\n  outColor = vec4(gl_FragCoord.xy / u_resolution, fract(u_time), 1.0);\n}',
      ),
      broken: rt.checkCustom(gl, 'void main() {\n  vec3 a = c0;\n  o = vec4(a, 1.0)\n}'),
      empty: rt.checkCustom(gl, '   '),
    }
  })
  expect(r.plain).toEqual({ ok: true })
  expect(r.shadertoy).toEqual({ ok: true })
  expect(r.shaderpad).toEqual({ ok: true })
  expect(r.broken).toMatchObject({ ok: false })
  // The missing semicolon is reported on line 3 or 4 of the user's own text (drivers differ).
  expect([3, 4]).toContain((r.broken as { line: number }).line)
  expect(r.empty).toMatchObject({ ok: false })
})

test("the exported page's player puts a playing canvas behind the layer and keeps its content above", async ({
  page,
}) => {
  await withRuntime(
    page,
    '<div data-b-id="hero" style="width:320px;height:180px;background:linear-gradient(#123,#456)"><h1 style="margin:0;color:white">Title</h1></div>',
  )
  await page.evaluate(() => {
    const rt = (window as unknown as { __rt: { boot: (l: unknown[]) => void } }).__rt
    rt.boot([{ sel: '[data-b-id="hero"]', shader: 'warp', colors: ['#0b1020', '#7c5cff', '#00c2ff'], speed: 30 }])
  })
  const cv = page.locator('[data-b-id="hero"] > canvas[data-shader="warp"]')
  await expect(cv).toHaveCount(1)
  const box = await cv.boundingBox()
  expect(box?.width).toBe(320)
  expect(box?.height).toBe(180)
  const order = await page.evaluate(() => {
    const el = document.querySelector('[data-b-id="hero"]') as HTMLElement
    return {
      first: el.firstElementChild?.tagName,
      isolation: getComputedStyle(el).isolation,
      position: getComputedStyle(el).position,
    }
  })
  expect(order).toEqual({ first: 'CANVAS', isolation: 'isolate', position: 'relative' })
  // The title still paints above the shader.
  const top = await page.evaluate(() => {
    const h = document.querySelector('h1') as HTMLElement
    const r = h.getBoundingClientRect()
    return document.elementFromPoint(r.left + 5, r.top + 5)?.tagName
  })
  expect(top).toBe('H1')
})
