// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Scripted design tasks run through Beryl's MCP boundary (BUILD §7 "Evals"). Each task makes its
 * own frame, replays the calls an agent would make, and asserts the resulting document. Timings
 * are collected by the runner and checked against the speed budgets.
 */

import path from 'node:path'

/** Ids in summary lines (`tag name #id W×H "text"`). */
export const idsIn = (text) => [...text.matchAll(/#([A-Za-z0-9_-]{6,})/g)].map((m) => m[1])

export function expect(ok, what) {
  if (!ok) throw new Error(what)
}

const CARD = (name, title, body) =>
  `<div data-b-name="${name}" style="display:flex;flex-direction:column;gap:8px;padding:20px;border-radius:12px;background:#f3f6f8">` +
  `<p style="margin:0;font-size:13px;color:#4a5866">${title}</p><p style="margin:0;font-size:28px;font-weight:600;color:#0f1d2b">${body}</p></div>`

/** @type {{ name: string, run: (t: import('./run.mjs').Ctx) => Promise<void> }[]} */
export const TASKS = [
  {
    name: 'restyle a button',
    async run(t) {
      const f = await t.frame('<button data-b-name="Buy" style="padding:12px 20px">Buy</button>')
      const b = await t.id(f, 'Buy')
      await t.ops(f, [
        { op: 'set_styles', id: b, styles: { background: '#0f1d2b', color: '#ffffff', 'border-radius': '10px' } },
      ])
      const html = await t.html(b)
      expect(html.includes('background: #0f1d2b') || html.includes('background:#0f1d2b'), 'background set')
      expect(html.includes('border-radius'), 'radius set')
    },
  },
  {
    name: 'retext a list',
    async run(t) {
      const f = await t.frame('<ul data-b-name="List"><li>One</li><li>Two</li><li>Three</li></ul>')
      const items = idsIn((await t.call('find_nodes', { tag: 'li', frame: f })).text)
      expect(items.length === 3, '3 items')
      await t.ops(
        f,
        items.map((id, i) => ({ op: 'set_text', id, text: ['Tides', 'Swells', 'Winds'][i] })),
      )
      const html = await t.html(f)
      expect(['Tides', 'Swells', 'Winds'].every((w) => html.includes(w)) && !html.includes('Three'), 'new text')
    },
  },
  {
    name: 'add a pricing section',
    async run(t) {
      const f = await t.frame('<main data-b-name="Page" style="padding:48px"></main>')
      const main = await t.id(f, 'Page')
      const r = await t.call('write_html', {
        parent: main,
        html: `<section data-b-name="Pricing" style="display:grid;grid-template-columns:repeat(3,1fr);gap:16px">${CARD('Pricing card', 'Starter', '$0')}${CARD('Pricing card', 'Pro', '$12')}${CARD('Pricing card', 'Team', '$40')}</section>`,
      })
      expect(r.json.createdIds.length >= 10, 'layers created')
      expect(idsIn((await t.call('find_nodes', { name: 'Pricing card', frame: f })).text).length === 3, '3 cards')
    },
  },
  {
    name: 'fix overflow',
    async run(t) {
      const f = await t.frame('<div data-b-name="Wide" style="width:900px;height:40px;background:#e8eef3"></div>', {
        w: 400,
        h: 300,
      })
      const before = await t.call('inspect_frame', { id: f })
      expect(
        before.json.problems.some((p) => p.kind === 'overflow'),
        'overflow found',
      )
      await t.ops(f, [{ op: 'set_styles', id: await t.id(f, 'Wide'), styles: { width: '100%' } }])
      const after = await t.call('inspect_frame', { id: f })
      expect(!after.json.problems.some((p) => p.kind === 'overflow'), 'overflow gone')
    },
  },
  {
    name: 'apply a token',
    async run(t) {
      const f = await t.frame(
        '<div data-b-name="Root" style="--accent:#2068cb;padding:24px"><button data-b-name="Cta">Go</button></div>',
      )
      const b = await t.id(f, 'Cta')
      await t.ops(f, [{ op: 'apply_token', id: b, property: 'background', token: '--accent' }])
      expect((await t.html(b)).includes('var(--accent)'), 'token applied')
    },
  },
  {
    name: 'build a mobile screen',
    async run(t) {
      const f = await t.frame(
        '<div data-b-name="Screen" style="display:flex;flex-direction:column;gap:16px;padding:47px 20px 34px;height:100%;box-sizing:border-box"><h1 style="margin:0;font-size:32px">Today</h1>' +
          CARD('Tide', 'Point Lobos', '+1.8 m') +
          '<nav data-b-name="Tab bar" style="margin-top:auto;display:flex;justify-content:space-around;height:56px;align-items:center"><span>Home</span><span>Map</span><span>You</span></nav></div>',
        { w: 390, h: 844 },
      )
      const info = await t.call('get_node_info', { ids: [f] })
      expect(info.text.includes('390') && info.text.includes('844'), 'phone size')
      const ins = await t.call('inspect_frame', { id: f })
      expect(!ins.json.problems.some((p) => p.kind === 'overflow' || p.kind === 'clipped-text'), 'fits the phone')
    },
  },
  {
    name: 'make three variants',
    async run(t) {
      const f = await t.frame(CARD('Hero card', 'Plan', 'Starter'), { w: 320, h: 200 })
      const r = await t.call('duplicate_frames', { ids: [f] })
      const r2 = await t.call('duplicate_frames', { ids: [f] })
      const copies = [r.json.created[0].id, r2.json.created[0].id]
      expect(copies.every(Boolean), 'two copies')
      for (const [i, c] of copies.entries()) {
        const p = idsIn((await t.call('find_nodes', { text: 'Starter', frame: c })).text)[0]
        await t.ops(c, [{ op: 'set_text', id: p, text: ['Pro', 'Team'][i] }])
      }
      expect((await t.html(copies[1])).includes('Team'), 'variant retexted')
    },
  },
  {
    name: 'rename layers',
    async run(t) {
      const f = await t.frame('<div><p>Header</p></div>')
      const p = idsIn((await t.call('find_nodes', { text: 'Header', frame: f })).text)[0]
      await t.ops(f, [{ op: 'rename', id: p, name: 'Page title' }])
      expect(idsIn((await t.call('find_nodes', { name: 'Page title', frame: f })).text)[0] === p, 'found by name')
    },
  },
  {
    name: 'reorder with move',
    async run(t) {
      const f = await t.frame('<div data-b-name="Stack"><p data-b-name="A">A</p><p data-b-name="B">B</p></div>')
      await t.ops(f, [{ op: 'move', id: await t.id(f, 'B'), position: 'first' }])
      const html = await t.html(await t.id(f, 'Stack'))
      expect(html.indexOf('>B<') < html.indexOf('>A<'), 'B first')
    },
  },
  {
    name: 'reparent into a card',
    async run(t) {
      const f = await t.frame(
        '<div data-b-name="Card" style="padding:16px"></div><p data-b-name="Loose">Loose text</p>',
      )
      const card = await t.id(f, 'Card')
      await t.ops(f, [{ op: 'reparent', id: await t.id(f, 'Loose'), parent: card, position: 'last' }])
      expect((await t.html(card)).includes('Loose text'), 'moved inside')
    },
  },
  {
    name: 'delete layers',
    async run(t) {
      const f = await t.frame('<p data-b-name="Keep">Keep</p><p data-b-name="Drop">Drop</p>')
      await t.ops(f, [{ op: 'delete', ids: [await t.id(f, 'Drop')] }])
      const html = await t.html(f)
      expect(html.includes('Keep') && !html.includes('Drop'), 'deleted')
    },
  },
  {
    name: 'replace a section',
    async run(t) {
      const f = await t.frame('<section data-b-name="Old"><p>Old copy</p></section>')
      await t.ops(f, [
        {
          op: 'replace_html',
          id: await t.id(f, 'Old'),
          html: '<section data-b-name="New"><h2>Fresh copy</h2></section>',
        },
      ])
      const html = await t.html(f)
      expect(html.includes('Fresh copy') && !html.includes('Old copy'), 'replaced')
    },
  },
  {
    name: 'set attributes',
    async run(t) {
      const f = await t.frame('<img data-b-name="Photo" style="width:200px;height:120px">')
      const img = await t.id(f, 'Photo')
      await t.ops(f, [{ op: 'set_attributes', id: img, attributes: { alt: 'Waves at dawn' } }])
      expect((await t.html(img)).includes('alt="Waves at dawn"'), 'alt set')
    },
  },
  {
    name: 'stream a large section',
    async run(t) {
      const f = await t.frame('<main data-b-name="Body"></main>')
      const body = await t.id(f, 'Body')
      const html = `<section data-b-name="Grid" style="display:grid;grid-template-columns:repeat(3,1fr);gap:16px">${['A', 'B', 'C', 'D', 'E', 'F'].map((n) => CARD(`Station ${n}`, n, '1 m')).join('')}</section>`
      const parts = html.match(/[\s\S]{1,300}/g)
      for (const [i, chunk] of parts.entries()) {
        await t.call('stream_html', { parent: body, chunk, start: i === 0, done: i === parts.length - 1 })
      }
      expect(idsIn((await t.call('find_nodes', { name: 'Station', frame: f })).text).length === 6, '6 cards streamed')
    },
  },
  {
    name: 'a stale structural write is refused',
    async run(t) {
      const f = await t.frame('<div data-b-name="Box"><p>One</p></div>')
      const box = await t.id(f, 'Box')
      await t.ops(f, [{ op: 'insert_html', parent: box, html: '<p>Two</p>', position: 'last' }])
      const r = await t.call('apply_ops', { frame: f, rev: 0, ops: [{ op: 'delete', ids: [box] }] })
      expect(r.isError || (r.json?.conflicts?.length ?? 0) > 0 || r.json?.applied === false, 'conflict reported')
      expect((await t.html(f)).includes('Two'), 'nothing lost')
    },
  },
  {
    name: 'claim and release',
    async run(t) {
      const f = await t.frame('<div data-b-name="Hold"><p>Mine</p></div>')
      const id = await t.id(f, 'Hold')
      const c = await t.call('claim_nodes', { ids: [id] })
      expect(!c.isError, 'claimed')
      const r = await t.call('release_nodes', { ids: [id] })
      expect(!r.isError, 'released')
    },
  },
  {
    name: 'query with a CSS selector',
    async run(t) {
      const f = await t.frame('<h1>Title</h1><h2>Sub</h2><p>Body</p>')
      const r = await t.call('query_nodes', { selector: 'h1, h2', frame: f })
      expect(r.json.results[0].count === 2 && r.json.results[0].nodes[0].tag === 'h1', 'two headings')
    },
  },
  {
    name: 'orient with a tree summary',
    async run(t) {
      const f = await t.frame(CARD('Summary card', 'Label', 'Value'))
      const r = await t.call('get_tree_summary', { id: f })
      expect(r.text.includes('Summary card') && r.text.includes('Value'), 'summary lines')
    },
  },
  {
    name: 'lint finds low contrast',
    async run(t) {
      const f = await t.frame('<p style="color:#cccccc;font-size:14px">Barely there</p>')
      const r = await t.call('lint', { id: f })
      expect(
        r.json.findings.some((x) => x.rule === 'color-contrast'),
        'contrast finding',
      )
    },
  },
  {
    name: 'fix_lint fixes tiny text and spacing',
    async run(t) {
      const f = await t.frame(
        '<div data-b-name="Row" style="display:flex;gap:13px"><p style="font-size:9px">Tiny</p><p>Normal</p></div>',
      )
      const r = await t.call('fix_lint', { id: f })
      expect(r.json.fixed >= 2, 'fixed')
      const again = await t.call('lint', { id: f })
      expect(
        !again.json.findings.some((x) => x.rule === 'min-text-size' || x.rule === 'consistent-spacing'),
        'clean after fix',
      )
    },
  },
  {
    name: 'analyze finds a component candidate',
    async run(t) {
      const f = await t.frame(
        `<div style="display:flex;gap:16px">${CARD('A', 'One', '1')}${CARD('B', 'Two', '2')}${CARD('C', 'Three', '3')}</div>`,
      )
      const r = await t.call('analyze', { id: f, kind: 'clusters' })
      expect(
        r.json.clusters.some((c) => c.uses >= 3),
        'repeated structure',
      )
    },
  },
  {
    name: 'screenshot a frame',
    async run(t) {
      const f = await t.frame(CARD('Shot', 'See', 'this'), { w: 1440, h: 3000 })
      const r = await t.call('get_screenshot', { id: f })
      expect(r.images.length === 1, 'an image')
      t.budget('screenshot-frame', r.ms, 400)
    },
  },
  {
    name: 'screenshot a layer',
    async run(t) {
      const f = await t.frame(CARD('Shot layer', 'See', 'this'))
      const r = await t.call('get_screenshot', { id: await t.id(f, 'Shot layer') })
      expect(r.images.length === 1, 'an image')
      t.budget('screenshot-layer', r.ms, 150, { soft: true })
    },
  },
  {
    name: 'inspect finds clipped text',
    async run(t) {
      const f = await t.frame(
        '<p style="width:80px;height:20px;overflow:hidden;white-space:nowrap">A sentence that is far too long</p>',
      )
      const r = await t.call('inspect_frame', { id: f })
      expect(
        r.json.problems.some((p) => p.kind === 'clipped-text'),
        'clipped',
      )
    },
  },
  {
    name: 'undo and redo the agent’s own change',
    async run(t) {
      const f = await t.frame('<p data-b-name="Line">Before</p>')
      const p = await t.id(f, 'Line')
      await new Promise((r) => setTimeout(r, 600))
      await t.ops(f, [{ op: 'set_text', id: p, text: 'After' }])
      await t.call('undo', {})
      expect((await t.html(p)).includes('Before'), 'undone')
      await t.call('redo', {})
      expect((await t.html(p)).includes('After'), 'redone')
    },
  },
  {
    name: 'manage pages',
    async run(t) {
      const pg = await t.call('create_page', { name: 'Eval page' })
      await t.call('rename_page', { page: pg.json.id, name: 'Eval page renamed' })
      const l = await t.call('list_pages', {})
      expect(l.text.includes('Eval page renamed'), 'renamed page listed')
      await t.call('open_canvas', { page: t.page })
    },
  },
  {
    name: 'save a version',
    async run(t) {
      await t.frame('<p>Versioned</p>')
      await t.call('save_version', { name: 'Eval checkpoint' })
      expect((await t.call('list_versions', {})).text.includes('Eval checkpoint'), 'listed')
    },
  },
  {
    name: 'guidelines and decisions',
    async run(t) {
      await t.call('set_guidelines', { text: 'Use Geist. Radius 12 on cards.' })
      await t.call('save_decision', { what: 'Cards use radius 12', why: 'Matches the brand' })
      const g = await t.call('get_guidelines', {})
      expect(g.text.includes('Radius 12') && g.text.includes('Cards use radius 12'), 'memory kept')
    },
  },
  {
    name: 'scripts and handlers are dropped, and said so',
    async run(t) {
      const f = await t.frame('<div data-b-name="Safe"></div>')
      const r = await t.call('write_html', {
        parent: await t.id(f, 'Safe'),
        html: '<p onclick="x()">Hi</p><script>alert(1)</script>',
      })
      expect((r.json.dropped?.length ?? 0) > 0, 'dropped reported')
      const html = await t.html(f)
      expect(!html.includes('<script') && !html.includes('onclick'), 'not stored')
    },
  },
  {
    name: 'Tailwind classes render',
    async run(t) {
      const f = await t.frame(
        '<div data-b-name="Tw" class="p-4 rounded-xl bg-slate-100"><p class="text-lg font-semibold">Tailwind</p></div>',
      )
      const r = await t.call('get_computed_styles', {
        id: await t.id(f, 'Tw'),
        props: ['padding-top', 'border-top-left-radius'],
      })
      expect(r.text.includes('16px') && r.text.includes('12px'), 'classes applied')
    },
  },
  {
    name: 'glass nav bar over a photo keeps AA text',
    async run(t) {
      const f = await t.frame(
        '<div data-b-name="Scene" style="position:relative;height:100%;background:linear-gradient(160deg,#1d4e89,#0b1d33)">' +
          '<nav data-b-name="Nav" style="position:absolute;top:16px;left:16px;right:16px;height:56px;display:flex;align-items:center;padding:0 20px;border-radius:16px;background:rgba(10,20,35,.55);color:#ffffff;font-size:15px">Harbor</nav></div>',
        { w: 600, h: 400 },
      )
      const nav = await t.id(f, 'Nav')
      const r = await t.ops(f, [
        { op: 'set_material', ids: [nav], material: { kind: 'glass', blur: '20', tint: '0.55' } },
      ])
      expect(r.applied !== false, 'material set')
      const ins = await t.call('inspect_frame', { id: f })
      expect(!ins.json.problems.some((p) => p.kind === 'low-contrast'), 'text stays AA')
    },
  },
  {
    name: 'rich text rows are not empty; type details are kept',
    async run(t) {
      const f = await t.frame(
        '<div data-b-name="Price row" style="display:flex;gap:8px;align-items:baseline"><span style="font-size:40px;font-variant-numeric:tabular-nums">$24</span><span>per seat / month</span></div>' +
          '<h2 data-b-name="Headline" style="text-wrap:balance">Everything a small team needs</h2>',
      )
      const r = await t.call('lint', { id: f })
      expect(!r.json.findings.some((x) => x.rule === 'no-empty-frames'), 'row with runs is not empty')
      const html = await t.html(f)
      expect(html.includes('font-variant-numeric') && html.includes('text-wrap'), 'type details kept')
    },
  },
  {
    name: 'put a bundled icon in a button',
    async run(t) {
      const f = await t.frame(
        '<button data-b-name="Cart" style="display:flex;gap:8px;align-items:center;padding:10px 16px">Cart</button>',
      )
      const r = await t.call('search_icons', { query: 'shopping cart', set: 'lucide', limit: 3, size: 18, stroke: 1.5 })
      expect(r.json.results.length > 0 && r.json.results[0].id.includes('cart'), 'found a cart')
      t.budget('search_icons', r.ms, 50)
      // The button is a text layer, so the icon goes in by replacing it with markup that keeps the text.
      const svg = r.json.results[0].svg
      await t.ops(f, [
        {
          op: 'replace_html',
          id: await t.id(f, 'Cart'),
          html: `<button data-b-name="Cart" style="display:flex;gap:8px;align-items:center;padding:10px 16px">${svg}Cart</button>`,
        },
      ])
      const html = await t.html(f)
      expect(html.includes('<svg') && html.includes('stroke-width="1.5"'), 'icon inserted')
    },
  },
  {
    name: 'export static HTML',
    async run(t) {
      const f = await t.frame(CARD('Export me', 'Out', 'Now'))
      const r = await t.call('export', { id: f, format: 'html' })
      expect(r.text.startsWith('<!doctype html') || r.text.toLowerCase().includes('<html'), 'a document')
      expect(r.text.includes('Now'), 'content')
    },
  },
  {
    name: 'list curated offline backgrounds',
    async run(t) {
      const r = await t.call('list_backgrounds', { mood: 'dark' })
      expect(Array.isArray(r.json?.backgrounds) && r.json.backgrounds.length > 0, 'backgrounds listed')
      const bg = r.json.backgrounds[0]
      expect(typeof bg.css === 'string' && typeof bg.textColor === 'string', 'css and AA textColor present')
      const f = await t.frame(
        `<div data-b-name="Backdrop" style="width:100%;height:100%;padding:32px;background:${bg.css};color:${bg.textColor}"><h1 style="margin:0">Curated</h1></div>`,
        { w: 640, h: 360 },
      )
      expect((await t.html(f)).includes('Curated'), 'background rendered')
    },
  },
  {
    name: 'import a local PNG asset and vectorize it',
    async run(t) {
      const iconPath = path.resolve('src-tauri/icons/32x32.png')
      const imp = await t.allowed('import_asset', { path: iconPath, name: 'beryl-icon', license: 'AGPL-3.0-only' })
      expect(imp.json?.url?.startsWith('beryl-asset:'), 'beryl-asset URL returned')
      const f = await t.frame(
        `<img data-b-name="Asset" src="${imp.json.url}" alt="Beryl" style="width:32px;height:32px">`,
        { w: 200, h: 200 },
      )
      const exported = await t.call('export', { id: f, format: 'html' })
      expect(exported.text.includes('data:image/png;base64,'), 'beryl-asset resolved on export')
      const vec = await t.call('vectorize_image', { target: imp.json.url, colormode: 'color', filterSpeckle: 2 })
      expect(
        vec.json?.svg?.includes('<svg') && vec.json?.width === 32 && vec.json?.height === 32,
        `vectorized to SVG (got: ${vec.text})`,
      )
    },
  },
  {
    name: 'upload_font enforces open-licence gate and installs OFL face',
    async run(t) {
      const fontPath = path.resolve('src/ui/fonts/Geist-Variable.woff2')
      const refused = await t.call('upload_font', {
        path: fontPath,
        family: 'Proprietary Sans',
        license: 'Commercial',
      })
      expect(
        refused.json?.refused === true && Array.isArray(refused.json?.swaps) && refused.json.swaps.length > 0,
        'proprietary refused with swaps',
      )
      const ok = await t.allowed('upload_font', {
        path: fontPath,
        family: 'Eval Geist',
        license: 'OFL-1.1',
        weight: '100 900',
      })
      expect(ok.json?.refused !== true && ok.json?.family === 'Eval Geist', 'OFL font installed')
    },
  },
  {
    name: 'design kits return sanitized zero-drop pattern blueprints',
    async run(t) {
      const kits = await t.call('list_design_kits', {})
      expect(Array.isArray(kits.json?.kits) && kits.json.kits.length >= 6, 'all 6 design kits listed')
      const pat = await t.call('get_design_pattern', { id: 'openui-kpi-strip', theme: 'dark' })
      expect(pat.json?.html?.includes('tabular-nums'), 'pattern HTML returned')
      const f = await t.frame(pat.json.html, { w: 960, h: 240 })
      const html = await t.html(f)
      expect(html.includes('Net revenue') && html.includes('<svg'), 'pattern rendered cleanly in frame')
    },
  },
  {
    name: 'mirror_frame serves live loopback HTML preview',
    async run(t) {
      const f = await t.frame('<div data-b-name="MirrorBox" style="padding:24px"><h1>Live Mirror</h1></div>', {
        w: 640,
        h: 360,
      })
      const m = await t.call('mirror_frame', { id: f })
      expect(m.json?.url?.startsWith('http://127.0.0.1:'), 'loopback mirror URL returned')
      const res = await fetch(m.json.rawUrl)
      const body = await res.text()
      expect(res.ok && body.includes('Live Mirror'), 'live raw HTML fetched from mirror server')
    },
  },
  {
    name: 'task board tools: list_tasks, claim_task and complete_task',
    async run(t) {
      const before = await t.call('list_tasks', {})
      expect(Array.isArray(before.json?.tasks), 'list_tasks returns array')
      const miss = await t.call('claim_task', { id: 'no-such-task' })
      expect(miss.isError, 'claiming missing task errors')
      // Seed a queued task in the running app over CDP (if available) and claim + complete it via MCP.
      const { chromium } = await import('@playwright/test')
      const b = await chromium.connectOverCDP('http://127.0.0.1:9333').catch(() => null)
      const pg = b
        ?.contexts()[0]
        ?.pages()
        .find((p) => !p.url().includes('render.html'))
      if (pg) {
        const id = `eval-${Date.now().toString(36)}`
        await pg.evaluate(
          ({ id, page }) => {
            const w = window
            const proj = w.__beryl?.useDoc?.getState?.()?.project?.id
            if (!proj) return
            const runner = w.__beryl?.useRunner?.getState?.()
            if (runner && !runner.paused.includes(proj)) runner.togglePaused(proj)
            return w.__beryl.board.put(proj, {
              id,
              title: 'Eval task card',
              brief: 'Build a small badge',
              status: 'queued',
              page,
              agent: null,
              role: null,
              group: null,
              assignee: null,
              owner: null,
              slot: null,
              result: [],
              note: null,
              attempts: 0,
              created: 0,
              updated: 0,
            })
          },
          { id, page: t.page },
        )
        await b.close()
        const listed = await t.call('list_tasks', { status: 'queued' })
        expect(
          listed.json.tasks.some((k) => k.id === id),
          'seeded task visible in list_tasks',
        )
        const claimed = await t.call('claim_task', { id })
        expect(!claimed.isError && claimed.json?.id === id, 'claim_task succeeded')
        const f = await t.frame('<div data-b-name="Badge">Done</div>', { w: 240, h: 120 })
        const done = await t.call('complete_task', { id, frames: [f], note: 'Built badge' })
        expect(!done.isError && done.json?.status === 'done', 'complete_task marked done')
      } else if (b) {
        await b.close()
      }
    },
  },
  {
    name: 'screenshot verdict gate reminds on missing verdict and clears when provided',
    async run(t) {
      const bar = await t.call('canvas_guide', { topic: 'mobile-status-bar' })
      expect(!bar.isError && bar.text.includes('currentColor') && bar.text.includes('9:41'), 'mobile-status-bar topic')
      const f = await t.frame('<div data-b-name="Box" style="padding:20px"><p style="margin:0">Hello</p></div>', {
        w: 390,
        h: 240,
      })
      const shot = await t.call('get_screenshot', { id: f })
      expect(!shot.isError, 'screenshot taken')
      // Write without verdict -> reviewNotice attached.
      const w1 = await t.call('write_html', { parent: f, html: '<p style="margin:0">Second</p>' })
      expect(!w1.isError && typeof w1.json?.reviewNotice === 'string', 'reviewNotice reminded on missing verdict')
      // Screenshot again, then write WITH verdict -> no reviewNotice.
      await t.call('get_screenshot', { id: f })
      const w2 = await t.call('write_html', {
        parent: f,
        html: '<p style="margin:0">Third</p>',
        verdict: 'Verdict: spacing and contrast pass; fixing nothing.',
      })
      expect(!w2.isError && !w2.json?.reviewNotice, 'verdict cleared reviewNotice')
    },
  },
]
