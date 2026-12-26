// SPDX-License-Identifier: AGPL-3.0-only
// Copies the open page, the part on screen or one picked section for Beryl (D-253, D-283). The
// reading happens in worker.js; nothing is sent anywhere.

const $ = (id) => document.getElementById(id)
const say = (text) => {
  $('status').textContent = text
}
const SITES = { origins: ['https://*/*', 'http://*/*'] }
const BUTTONS = ['page', 'visible', 'section']
let last = 'page'

const explain = (e) => {
  const text = String(e?.message ?? e)
  return /cannot access|cannot be scripted|chrome:\/\/|gallery/i.test(text)
    ? 'Chrome does not let extensions read this page.'
    : text
}
const busy = (on) => {
  for (const id of BUTTONS) $(id).disabled = on
}
const current = async () => (await chrome.tabs.query({ active: true, currentWindow: true }))[0]

async function copy(mode) {
  last = mode
  busy(true)
  $('allow').hidden = true
  try {
    const tab = await current()
    say(mode === 'page' ? 'Reading the whole page…' : 'Reading what is on screen…')
    const r = await chrome.runtime.sendMessage({ berylRead: { tab: { id: tab.id, url: tab.url }, mode } })
    if (!r || r.error) throw new Error(r?.error ?? 'The page could not be read.')
    await navigator.clipboard.writeText(r.text)
    const n = r.missed
    say(`Copied. Press Ctrl V in Beryl.${n ? ` ${n} ${n === 1 ? 'picture' : 'pictures'} could not be read.` : ''}`)
    $('allow').hidden = !(n && !(await chrome.permissions.contains(SITES)))
  } catch (e) {
    say(explain(e))
  }
  busy(false)
}

async function pick() {
  try {
    const tab = await current()
    await chrome.scripting.executeScript({ target: { tabId: tab.id }, files: ['pick.js'] })
    window.close()
  } catch (e) {
    say(explain(e))
  }
}

$('page').addEventListener('click', () => void copy('page'))
$('visible').addEventListener('click', () => void copy('visible'))
$('section').addEventListener('click', () => void pick())
$('allow').addEventListener('click', async () => {
  if (await chrome.permissions.request(SITES)) void copy(last)
})
void current().then((tab) => {
  if (tab?.title) $('title').textContent = tab.title
})
