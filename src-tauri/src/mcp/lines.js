// SPDX-License-Identifier: AGPL-3.0-only
// Every piece of text on a page with how it looks, and the box it sits in (D-267). `d` is the
// document; the same script reads the design and the running app, so the two compare fairly.
const w = d.defaultView,
  out = [],
  root = d.body,
  seen = new Set()
const hex = (c) => {
  const m = /rgba?\(([\d.]+)[, ]+([\d.]+)[, ]+([\d.]+)(?:[,/ ]+([\d.]+))?/.exec(c)
  if (!m || m[4] === '0') return null
  const h = `#${[m[1], m[2], m[3]].map((n) => Math.round(n).toString(16).padStart(2, '0')).join('')}`
  return m[4] && m[4] !== '1' ? `${h} at ${Math.round(m[4] * 100)}%` : h
}
const boxOf = (el, r) => {
  for (let e = el, i = 0; e && e !== root && i < 4; e = e.parentElement, i++) {
    const s = w.getComputedStyle(e),
      b = e.getBoundingClientRect()
    if (b.height > Math.max(120, r.height * 4)) return null
    const fill = hex(s.backgroundColor),
      line = parseFloat(s.borderTopWidth) > 0 ? hex(s.borderTopColor) : null
    if (fill || line || s.boxShadow !== 'none')
      return {
        fill,
        border: line && `${parseFloat(s.borderTopWidth)}px ${line}`,
        radius: Math.min(parseFloat(s.borderTopLeftRadius) || 0, b.height / 2),
        w: Math.round(b.width),
        h: Math.round(b.height),
      }
  }
  return null
}
const add = (el, text, r) => {
  text = text.replace(/\s+/g, ' ').trim()
  if (!text || r.width < 1 || r.height < 1 || out.length >= 600) return
  const s = w.getComputedStyle(el)
  if (s.visibility === 'hidden' || +s.opacity === 0) return
  let id = null
  for (let e = el; e && !id; e = e.parentElement) id = e.dataset?.bId ?? null
  out.push({
    id,
    text: text.slice(0, 160),
    x: Math.round(r.x + w.scrollX),
    y: Math.round(r.y + w.scrollY),
    w: Math.round(r.width),
    h: Math.round(r.height),
    size: parseFloat(s.fontSize),
    weight: +s.fontWeight || 400,
    font: s.fontFamily.split(',')[0].replace(/["']/g, '').trim(),
    color: hex(s.color),
    line: parseFloat(s.lineHeight) || null,
    spacing: parseFloat(s.letterSpacing) || 0,
    box: boxOf(el, r),
  })
}
const walk = d.createTreeWalker(root, 4)
for (let n = walk.nextNode(); n; n = walk.nextNode()) {
  const el = n.parentElement
  if (!n.data.trim() || !el || /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|TITLE)$/.test(el.tagName) || el.closest('svg'))
    continue
  // A sentence with a bold word in it is one text, not three.
  let block = el
  while (block.parentElement && block !== root && w.getComputedStyle(block).display === 'inline')
    block = block.parentElement
  const own = [...block.childNodes].every((c) => c.nodeType !== 1 || w.getComputedStyle(c).display === 'inline')
    ? block
    : el
  if (seen.has(own)) continue
  seen.add(own)
  const range = d.createRange()
  range.selectNodeContents(own)
  // biome-ignore lint/performance/useDomNodeTextContent: the words as shown (capitals, hidden parts)
  add(own, own.innerText ?? own.textContent, range.getBoundingClientRect())
}
for (const el of root.querySelectorAll('input, textarea'))
  if (el.value || el.placeholder) add(el, el.value || el.placeholder, el.getBoundingClientRect())
