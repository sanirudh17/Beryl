// SPDX-License-Identifier: AGPL-3.0-only
// Copies the open page for Beryl (D-253): reads it with capture.js and puts it on the clipboard.
// Nothing is sent anywhere; a picture is only fetched again from its own site, and only once the
// person allows it.

const $ = (id) => document.getElementById(id)
const say = (text) => {
  $('status').textContent = text
}
const SITES = { origins: ['https://*/*', 'http://*/*'] }

/** A picture as PNG data, at most 1600 px a side (as capture.js draws them). */
async function picture(url) {
  if (!/^https?:/.test(url) || !(await chrome.permissions.contains(SITES))) return null
  const res = await fetch(url, { credentials: 'omit' })
  if (!res.ok) return null
  const bmp = await createImageBitmap(await res.blob())
  const k = Math.min(1, 1600 / Math.max(bmp.width, bmp.height))
  const c = document.createElement('canvas')
  c.width = Math.max(1, Math.round(bmp.width * k))
  c.height = Math.max(1, Math.round(bmp.height * k))
  c.getContext('2d').drawImage(bmp, 0, 0, c.width, c.height)
  return c.toDataURL('image/png')
}

chrome.runtime.onMessage.addListener((m, _from, reply) => {
  if (typeof m?.berylImage !== 'string') return false
  picture(m.berylImage).then(reply, () => reply(null))
  return true
})

// The next functions run in the page.
async function prepare() {
  globalThis.__berylPull = null
  globalThis.__berylLimit = 4000
  globalThis.__berylImage = (src) => chrome.runtime.sendMessage({ berylImage: src })
  globalThis.__berylScroll = [scrollX, scrollY]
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
  scrollTo({ left: globalThis.__berylScroll[0], top: globalThis.__berylScroll[1], behavior: 'instant' })
  return v
}

async function copy() {
  $('copy').disabled = true
  $('allow').hidden = true
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
    const target = { tabId: tab.id }
    say('Loading the whole page…')
    await chrome.scripting.executeScript({ target, func: prepare })
    say('Reading its layers…')
    await chrome.scripting.executeScript({ target, files: ['capture.js'] })
    const [{ result: raw }] = await chrome.scripting.executeScript({ target, func: result })
    const page = raw && JSON.parse(raw)
    if (!page?.html) throw new Error(page?.error ?? 'The page took too long to read.')
    const { html, title, width, height, images, notes, missed } = page
    // `--` would end the comment early.
    const head = JSON.stringify({ title, url: tab.url, width, height, images, notes }).replaceAll('--', '-\\u002d')
    await navigator.clipboard.writeText(`<!--beryl-page ${head}-->\n${html}`)
    const more = missed && !(await chrome.permissions.contains(SITES))
    say(
      `Copied. Press Ctrl V in Beryl.${missed ? ` ${missed} ${missed === 1 ? 'picture' : 'pictures'} could not be read.` : ''}`,
    )
    $('allow').hidden = !more
    $('copy').textContent = 'Copy again'
  } catch (e) {
    const text = String(e?.message ?? e)
    say(
      /cannot access|cannot be scripted|chrome:\/\/|gallery/i.test(text)
        ? 'Chrome does not let extensions read this page.'
        : text,
    )
  }
  $('copy').disabled = false
}

$('copy').addEventListener('click', () => void copy())
$('allow').addEventListener('click', async () => {
  if (await chrome.permissions.request(SITES)) void copy()
})
chrome.tabs.query({ active: true, currentWindow: true }).then(([tab]) => {
  if (tab?.title) $('title').textContent = tab.title
})
