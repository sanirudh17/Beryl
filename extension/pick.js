// SPDX-License-Identifier: AGPL-3.0-only
// Picks one section of the page to copy (D-283): it outlines what is under the pointer; a click
// copies it, arrow up takes the part around it, Esc leaves. Everything it draws lives in one
// closed shadow root, so the page's styles and the copy never meet it.
;(() => {
  globalThis.__berylStop?.()
  const host = document.createElement('div')
  host.style.cssText = 'all:initial;position:fixed;inset:0;z-index:2147483647;pointer-events:none'
  const root = host.attachShadow({ mode: 'closed' })
  root.innerHTML = `<style>
    .box { position: fixed; border-radius: 3px; background: rgb(90 90 255 / .1); box-shadow: 0 0 0 2px #5b5bf0; }
    .note { position: fixed; left: 50%; bottom: 24px; transform: translateX(-50%); padding: 9px 14px; border-radius: 10px;
      background: #1c1c1f; color: #f1f1f3; box-shadow: 0 6px 24px rgb(0 0 0 / .28); font: 500 13px/18px "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif; white-space: nowrap; }
  </style><div class="box" hidden></div><div class="note" role="status"></div>`
  const box = root.querySelector('.box')
  const note = root.querySelector('.note')
  note.textContent = 'Click a section to copy it. Up arrow for a larger part, Esc to cancel.'
  document.documentElement.appendChild(host)
  let el = null
  let timer = 0

  const draw = () => {
    box.hidden = !el
    if (!el) return
    const r = el.getBoundingClientRect()
    box.style.cssText = `left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px`
  }
  // The smallest thing worth copying: words inside a button or a paragraph mean the whole of it.
  const worth = (e) => {
    let at = e
    while (
      at?.parentElement &&
      at !== document.body &&
      (getComputedStyle(at).display.startsWith('inline') || at.closest('svg'))
    )
      at = at.closest('svg')?.parentElement ?? at.parentElement
    return at instanceof HTMLElement && at !== document.documentElement ? at : null
  }
  const over = (e) => {
    el = worth(document.elementFromPoint(e.clientX, e.clientY))
    draw()
  }
  const block = (e) => {
    e.preventDefault()
    e.stopImmediatePropagation()
  }
  const click = (e) => {
    block(e)
    over(e)
    take()
  }
  const take = () => {
    if (!el) return
    listen(false)
    box.hidden = true
    note.textContent = 'Reading its layers…'
    document.querySelector('[data-beryl-pick]')?.removeAttribute('data-beryl-pick')
    el.setAttribute('data-beryl-pick', '')
    chrome.runtime.sendMessage({ berylPicked: true })
  }
  const key = (e) => {
    if (e.key === 'Escape') {
      block(e)
      stop()
    } else if (e.key === 'ArrowUp' && el && el !== document.body) {
      block(e)
      el = el.parentElement ?? el
      draw()
    } else if (e.key === 'Enter' && el) {
      block(e)
      take()
    }
  }
  const listen = (on) => {
    const f = on ? 'addEventListener' : 'removeEventListener'
    window[f]('pointermove', over, true)
    window[f]('scroll', draw, true)
    window[f]('keydown', key, true)
    window[f]('click', click, true)
    for (const t of ['pointerdown', 'mousedown', 'pointerup', 'mouseup']) window[f](t, block, true)
  }
  const stop = () => {
    clearTimeout(timer)
    listen(false)
    host.remove()
  }
  globalThis.__berylStop = stop
  globalThis.__berylToast = (text, done) => {
    note.textContent = text
    if (done) timer = setTimeout(stop, 3200)
  }
  listen(true)
  window.focus()
})()
