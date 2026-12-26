// SPDX-License-Identifier: AGPL-3.0-only
// Reads a screen recording in a render window (D-271): samples it, keeps the moments where the
// picture changed and came to rest, and draws those as contact sheets. Sets window.__rec.
// biome-ignore format: the app loads this file as one expression
(arg) => {
  const rec = { done: false, sheets: [] }
  window.__rec = rec
  const video = document.createElement('video')
  const on = (name, ms = 15000) =>
    new Promise((ok, no) => {
      const t = setTimeout(() => no(new Error(`the recording did not answer (${name})`)), ms)
      video.addEventListener(name, () => { clearTimeout(t); ok() }, { once: true })
      video.addEventListener('error', () => { clearTimeout(t); no(new Error('this recording cannot be played here (mp4 with H.264, or webm)')) }, { once: true })
    })
  const seek = async (t) => {
    if (Math.abs(video.currentTime - t) < 0.001 && video.readyState >= 2) return
    const there = on('seeked')
    video.currentTime = t
    await there
  }
  const W = 96
  const work = async () => {
    video.crossOrigin = 'anonymous'
    video.muted = true
    video.preload = 'auto'
    const meta = on('loadeddata')
    video.src = arg.url
    await meta
    if (!Number.isFinite(video.duration)) {
      // A recording made in a browser has no length until it is read to its end.
      const known = on('durationchange')
      video.currentTime = 1e7
      await known
    }
    const [vw, vh] = [video.videoWidth, video.videoHeight]
    if (!vw) throw new Error('this file has no picture')
    const end = Math.min(arg.to ?? video.duration, video.duration)
    const from = Math.min(Math.max(0, arg.from ?? 0), Math.max(0, end - 0.05))
    const H = Math.max(1, Math.round((W * vh) / vw))
    const small = new OffscreenCanvas(W, H).getContext('2d', { willReadFrequently: true })
    const count = Math.min(120, Math.max(8, Math.round((end - from) * 8)))
    const step = (end - from) / count
    const seen = []
    let was = null
    const until = performance.now() + arg.budget
    for (let i = 0; i < count; i++) {
      if (performance.now() > until) {
        rec.short = true
        break
      }
      const t = from + step * i
      await seek(t)
      small.drawImage(video, 0, 0, W, H)
      const px = small.getImageData(0, 0, W, H).data
      let n = 0
      let [x0, y0, x1, y1] = [W, H, 0, 0]
      if (was)
        for (let p = 0; p < px.length; p += 4) {
          if (Math.abs(px[p] - was[p]) + Math.abs(px[p + 1] - was[p + 1]) + Math.abs(px[p + 2] - was[p + 2]) < 36) continue
          n++
          const [x, y] = [(p / 4) % W, Math.floor(p / 4 / W)]
          if (x < x0) x0 = x
          if (y < y0) y0 = y
          if (x > x1) x1 = x
          if (y > y1) y1 = y
        }
      was = px
      const pct = (v, of) => Math.round((v / of) * 100)
      seen.push({ t, n: n / (W * H), box: n ? [pct(x0, W), pct(y0, H), pct(x1 + 1, W), pct(y1 + 1, H)] : null })
    }
    // Runs of change. Each gives the still moment before it is over: where it came to rest.
    const runs = []
    for (const [i, s] of seen.entries()) {
      if (s.n < 0.002) continue
      const last = runs.at(-1)
      if (last && i - last.b <= 1) {
        last.b = i
        last.n = Math.max(last.n, s.n)
        last.box = [Math.min(last.box[0], s.box[0]), Math.min(last.box[1], s.box[1]), Math.max(last.box[2], s.box[2]), Math.max(last.box[3], s.box[3])]
      } else runs.push({ a: i, b: i, n: s.n, box: s.box })
    }
    const list = [{ t: from }]
    for (const r of runs) {
      const [a, b] = [seen[Math.max(0, r.a - 1)].t, seen[r.b].t]
      const m = { from: a, to: b, changed: Math.round(r.n * 100), box: r.box }
      // A long change (a scroll, a transition) is worth its middle too.
      if (r.b - r.a >= 4) list.push({ ...m, t: (a + b) / 2, mid: true })
      list.push({ ...m, t: Math.min(end - 0.01, b + Math.min(step, 0.1)) })
    }
    let picks = list
    if (arg.even) picks = Array.from({ length: arg.frames }, (_, i) => ({ t: from + ((end - from) * i) / Math.max(1, arg.frames - 1) - (i === arg.frames - 1 ? 0.01 : 0) }))
    else if (list.length > arg.frames) {
      const keep = new Set([...list.keys()].slice(1).sort((x, y) => list[y].changed - list[x].changed || x - y).slice(0, arg.frames - 1))
      picks = list.filter((_, i) => i === 0 || keep.has(i))
      rec.left = list.length - picks.length
    }
    const cols = vh > vw ? 4 : picks.length === 1 ? 1 : 2
    const cw = Math.min(vw, vh > vw ? 340 : cols === 1 ? 1200 : 700)
    const ch = Math.round((cw * vh) / vw)
    const per = cols * (vh > vw ? 1 : 3)
    for (let i = 0; i < picks.length; i += per) {
      const part = picks.slice(i, i + per)
      const c = document.createElement('canvas')
      c.width = Math.min(cols, part.length) * (cw + 8) - 8
      c.height = Math.ceil(part.length / cols) * (ch + 30) - 8
      const g = c.getContext('2d')
      g.fillStyle = '#fff'
      g.fillRect(0, 0, c.width, c.height)
      for (const [j, p] of part.entries()) {
        await seek(p.t)
        const [x, y] = [(j % cols) * (cw + 8), Math.floor(j / cols) * (ch + 30)]
        g.fillStyle = '#111'
        g.font = '600 14px system-ui'
        g.fillText(`${i + j + 1}   ${p.t.toFixed(2)} s`, x + 2, y + 15)
        g.imageSmoothingQuality = 'high'
        g.drawImage(video, x, y + 22, cw, ch)
      }
      rec.sheets.push(c.toDataURL('image/png').split(',')[1])
    }
    const r2 = (v) => (v === undefined ? undefined : Math.round(v * 100) / 100)
    rec.info = {
      seconds: r2(video.duration), size: [vw, vh], every: r2(step), left: rec.left, short: rec.short,
      moments: picks.map((p, i) => ({ n: i + 1, at: r2(p.t), change: p.box && [r2(p.from), r2(p.to)], percent: p.changed, box: p.box })),
    }
  }
  work()
    .catch((e) => { rec.error = String(e?.message ?? e) })
    .finally(() => {
      video.removeAttribute('src')
      video.load()
      rec.done = true
    })
}
