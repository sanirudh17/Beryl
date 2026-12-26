// SPDX-License-Identifier: AGPL-3.0-only
// Reads the open page for Beryl with capture.js and puts it on the clipboard (D-283). It runs here,
// not in the popup, because the popup closes as soon as a section is picked on the page. Nothing is
// sent anywhere; a picture is only fetched again from its own site, and only once that is allowed.

const SITES = { origins: ['https://*/*', 'http://*/*'] }

/** A picture as PNG data, at most 1600 px a side (as capture.js draws them). */
async function picture(url) {
  if (!/^https?:/.test(url) || !(await chrome.permissions.contains(SITES))) return null
  const res = await fetch(url, { credentials: 'omit' })
  if (!res.ok) return null
  const bmp = await createImageBitmap(await res.blob())
  const k = Math.min(1, 1600 / Math.max(bmp.width, bmp.height))
  const c = new OffscreenCanvas(Math.max(1, Math.round(bmp.width * k)), Math.max(1, Math.round(bmp.height * k)))
  c.getContext('2d').drawImage(bmp, 0, 0, c.width, c.height)
  const bytes = new Uint8Array(await (await c.convertToBlob({ type: 'image/png' })).arrayBuffer())
  let s = ''
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return `data:image/png;base64,${btoa(s)}`
}

// The next functions run in the page.
async function prepare(mode) {
  globalThis.__berylPull = null
  globalThis.__berylLimit = 4000
  globalThis.__berylImage = (src) => chrome.runtime.sendMessage({ berylImage: src })
  globalThis.__berylScroll = [scrollX, scrollY]
  globalThis.__berylSelector = mode === 'section' ? '[data-beryl-pick]' : 'body'
  globalThis.__berylClip = mode === 'visible' ? { top: 0, left: 0, right: innerWidth, bottom: innerHeight } : null
  if (mode !== 'page') return
  // Pictures that load on scroll: walk down the page once.
  const step = Math.max(400, innerHeight * 0.9)
  const end = Date.now() + 8000
  for (let y = 0; y < document.documentElement.scrollHeight && Date.now() < end; y += step) {
    scrollTo({ top: y, behavior: 'instant' })
    await new Promise((r) => setTimeout(r, 120))
  }
  scrollTo({ top: 0, behavior: 'instant' })
  await new Promise((r) => setTimeout(r, 250))
}
async function result() {
  const end = Date.now() + 60000
  while (!globalThis.__berylPull && Date.now() < end) await new Promise((r) => setTimeout(r, 100))
  const v = globalThis.__berylPull
  globalThis.__berylPull = null
  document.querySelector('[data-beryl-pick]')?.removeAttribute('data-beryl-pick')
  scrollTo({ left: globalThis.__berylScroll[0], top: globalThis.__berylScroll[1], behavior: 'instant' })
  return v
}
/** The page's own document writes the clipboard: it has the focus once the popup is gone. */
function write(text) {
  const t = document.createElement('textarea')
  t.value = text
  t.style.cssText = 'position:fixed;left:-9999px;top:0'
  document.body.appendChild(t)
  const had = document.activeElement
  t.select()
  const ok = document.execCommand('copy')
  t.remove()
  had?.focus?.({ preventScroll: true })
  return ok
}

async function read(tab, mode) {
  const target = { tabId: tab.id }
  await chrome.scripting.executeScript({ target, func: prepare, args: [mode] })
  await chrome.scripting.executeScript({ target, files: ['capture.js'] })
  const [{ result: raw }] = await chrome.scripting.executeScript({ target, func: result })
  const page = raw && JSON.parse(raw)
  if (!page?.html) throw new Error(page?.error ?? 'The page took too long to read.')
  const { html, title, width, height, images, notes, missed } = page
  // `--` would end the comment early.
  const head = JSON.stringify({ title, url: tab.url, width, height, images, notes }).replaceAll('--', '-\\u002d')
  return { text: `<!--beryl-page ${head}-->\n${html}`, missed }
}

const toast = (tab, text, done) =>
  chrome.scripting
    .executeScript({ target: { tabId: tab.id }, func: (t, d) => globalThis.__berylToast?.(t, d), args: [text, done] })
    .catch(() => {})

chrome.runtime.onMessage.addListener((m, from, reply) => {
  if (typeof m?.berylImage === 'string') {
    picture(m.berylImage).then(reply, () => reply(null))
    return true
  }
  if (m?.berylRead) {
    read(m.berylRead.tab, m.berylRead.mode).then(reply, (e) => reply({ error: String(e?.message ?? e) }))
    return true
  }
  if (m?.berylPicked && from.tab) {
    const tab = from.tab
    read(tab, 'section')
      .then(async ({ text, missed }) => {
        const [{ result: ok }] = await chrome.scripting.executeScript({
          target: { tabId: tab.id },
          func: write,
          args: [text],
        })
        if (!ok) throw new Error('Chrome did not allow copying. Try again.')
        const left = missed ? ` ${missed} ${missed === 1 ? 'picture' : 'pictures'} could not be read.` : ''
        await toast(tab, `Copied. Press Ctrl V in Beryl.${left}`, true)
      })
      .catch((e) => toast(tab, String(e?.message ?? e), true))
  }
  return false
})
