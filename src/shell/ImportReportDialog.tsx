// SPDX-License-Identifier: AGPL-3.0-only
/**
 * Honest import report and missing-font swap dialog (step 13, BUILD §11, D-176).
 *
 * Quiet, scannable summary of a Figma (`.fig` or clipboard), `.pen`, or `.sketch` import:
 * one plain fidelity summary line, an inline missing-font prompt when needed, understated
 * filter tabs, and clickable layer rows that select and frame the node on the canvas.
 */

import * as Dialog from '@radix-ui/react-dialog'
import { useEffect, useMemo, useState } from 'react'
import { commands, type FontSwap, type ImportNodeReport, type ImportStatus } from '../bindings'
import { zoomToSelection } from '../canvas/commands'
import { FONTS, useProjectFonts } from '../canvas/fonts'
import { useSel } from '../canvas/selection'
import { useDoc } from '../doc/store'
import { inTauri } from '../state/settings'
import { I } from '../ui/icons'
import { Button, cx, radioKeys } from '../ui/kit'
import { useImportReport } from './importReportStore'

export { useImportReport } from './importReportStore'

type Filter = 'all' | 'attention' | 'exact' | 'fixed'

const FORMAT_BADGE: Record<string, string> = {
  fig: '.FIG',
  'figma-clipboard': 'FIGMA',
  pen: '.PEN',
  sketch: '.SKETCH',
}

const STATUS_META: Record<ImportStatus, { label: string; dot: string; text: string }> = {
  exact: { label: 'Exact', dot: 'bg-[var(--success)]', text: 'text-[var(--success)]' },
  approximated: { label: 'Approximated', dot: 'bg-[var(--warning)]', text: 'text-[var(--warning)]' },
  rasterized: { label: 'Rasterized', dot: 'bg-[var(--accent)]', text: 'text-[var(--accent)]' },
  failed: { label: 'Failed', dot: 'bg-[var(--danger)]', text: 'text-[var(--danger)]' },
}

/** Selects and frames an imported layer, first opening the page the import landed on. */
async function focusNode(nodeId: string, page: string) {
  if (!nodeId) return
  const doc = useDoc.getState()
  if (page && doc.pageId !== page) await doc.switchPage(page)
  const { nodes, say } = useDoc.getState()
  if (!nodes.has(nodeId)) {
    say('That layer is no longer on the canvas')
    return
  }
  useSel.getState().set([nodeId])
  requestAnimationFrame(() => zoomToSelection())
}

function NodeRow({
  item,
  showStatus,
  onPick,
}: {
  item: ImportNodeReport
  showStatus: boolean
  onPick: (id: string) => void
}) {
  const meta = STATUS_META[item.status]
  const clickable = Boolean(item.nodeId)
  return (
    <li>
      <button
        type="button"
        disabled={!clickable}
        onClick={() => onPick(item.nodeId)}
        className={cx(
          'flex w-full items-start gap-3 rounded-row px-3 py-2 text-left transition-colors motion',
          clickable ? 'hover:bg-[var(--hover)] active:bg-[var(--press)]' : 'opacity-65',
        )}
      >
        <span aria-hidden className={cx('mt-[6px] size-[7px] shrink-0 rounded-full', meta.dot)} />
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline justify-between gap-3">
            <span className="t-body min-w-0 flex-1 truncate font-medium text-ink">{item.name || 'Layer'}</span>
            {showStatus && item.status !== 'exact' && (
              <span className={cx('t-label shrink-0', meta.text)}>{meta.label}</span>
            )}
          </div>
          {item.reason && <p className="t-secondary mt-0.5 leading-[17px] text-ink-2">{item.reason}</p>}
        </div>
      </button>
    </li>
  )
}

function MissingFontsDialog() {
  const { report, fontsOpen, closeFonts, setReport } = useImportReport()
  const projectFonts = useProjectFonts((s) => s.fonts)
  const [choices, setChoices] = useState<Record<string, string>>({})
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const allFonts = useMemo(() => {
    const names = new Set<string>()
    const list: { family: string; category: string }[] = []
    for (const f of [...projectFonts, ...FONTS]) {
      const k = f.family.toLowerCase()
      if (names.has(k)) continue
      names.add(k)
      list.push({ family: f.family, category: f.category })
    }
    return list
  }, [projectFonts])

  useEffect(() => {
    if (!fontsOpen || !report) return
    const next: Record<string, string> = {}
    for (const mf of report.missingFonts) next[mf.family] = mf.suggestedSwap || 'Inter'
    setChoices(next)
    setError(null)
  }, [fontsOpen, report])

  if (!report) return null

  const apply = async () => {
    const { project, pageId: current } = useDoc.getState()
    // Swap on the page the import landed on, not whichever page is open now.
    const pageId = report.page || current
    const swaps: FontSwap[] = report.missingFonts.map((mf) => ({
      from: mf.family,
      to: choices[mf.family] || mf.suggestedSwap || 'Inter',
    }))
    if (!inTauri || !project || !pageId) {
      setReport({ ...report, missingFonts: [] })
      closeFonts()
      return
    }
    setBusy(true)
    setError(null)
    try {
      const updated = await commands.applyFontSwaps(project.id, pageId, report.id, swaps)
      setReport(updated)
      useDoc.getState().say(swaps.length === 1 ? 'Swapped 1 font' : `Swapped ${swaps.length} fonts`)
      closeFonts()
    } catch (e) {
      setError(String(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog.Root open={fontsOpen} onOpenChange={(o) => !o && closeFonts()}>
      <Dialog.Portal>
        <Dialog.Overlay className="scrim fixed inset-0 z-50 bg-[rgb(0_0_0/0.34)]" />
        <Dialog.Content
          data-missing-fonts
          aria-describedby={undefined}
          className="pop dialog glass-pop fixed top-1/2 left-1/2 z-[60] flex max-h-[min(520px,calc(100vh-64px))] w-[min(440px,calc(100vw-48px))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-dialog text-ink outline-none"
        >
          <div className="flex items-start justify-between gap-3 px-6 pt-5 pb-4">
            <div>
              <Dialog.Title className="t-dialog-title">Swap missing fonts</Dialog.Title>
              <p className="t-secondary mt-1 text-ink-2">Replace missing faces with bundled open-licence fonts.</p>
            </div>
            <Dialog.Close asChild>
              <Button variant="ghost" size="sm" icon={I.close} aria-label="Close" />
            </Dialog.Close>
          </div>

          <div className="min-h-0 flex-1 space-y-2.5 overflow-y-auto px-6 pb-5">
            {report.missingFonts.map((mf) => (
              <div
                key={mf.family}
                className="flex items-center gap-3 rounded-[10px] border border-[var(--hairline)] px-3.5 py-2.5"
              >
                <div className="min-w-0 flex-1">
                  <p className="t-body truncate font-medium text-ink">{mf.family}</p>
                  <p className="t-secondary text-ink-2 tabular-nums">
                    {mf.count === 1 ? '1 layer' : `${mf.count} layers`}
                  </p>
                </div>
                <I.chevronRight size={14} className="shrink-0 text-ink-3" />
                {/* Native select (keyboard and type-ahead for free) with our own chevron, inset from the edge. */}
                <span className="relative w-[164px] shrink-0">
                  <select
                    aria-label={`Replace ${mf.family} with`}
                    value={choices[mf.family] ?? mf.suggestedSwap}
                    onChange={(e) => {
                      const v = e.currentTarget.value
                      setChoices((prev) => ({ ...prev, [mf.family]: v }))
                    }}
                    className="field h-8 w-full appearance-none truncate pr-8 pl-2.5 text-[12px] text-ink outline-none"
                  >
                    {allFonts.map((f) => (
                      <option key={f.family} value={f.family}>
                        {f.family}
                      </option>
                    ))}
                  </select>
                  <I.chevronDown
                    size={12}
                    aria-hidden
                    className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 text-ink-3"
                  />
                </span>
              </div>
            ))}
            {error && (
              <p role="alert" className="t-secondary text-danger">
                {error}
              </p>
            )}
          </div>

          <div className="flex items-center justify-end gap-2 border-t border-[var(--hairline)] px-6 py-3.5">
            <Dialog.Close asChild>
              <Button size="sm" variant="ghost">
                Keep original
              </Button>
            </Dialog.Close>
            <Button size="sm" variant="ink" disabled={busy} onClick={() => void apply()}>
              {busy ? 'Swapping…' : 'Apply swaps'}
            </Button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

export function ImportReportDialog() {
  const { report, open, close, openFonts } = useImportReport()
  const [filter, setFilter] = useState<Filter>('all')

  const attentionCount = (report?.approximated ?? 0) + (report?.rasterized ?? 0) + (report?.failed ?? 0)

  useEffect(() => {
    if (!open || !report) return
    setFilter(attentionCount > 0 ? 'attention' : 'all')
  }, [open, report, attentionCount])

  const filtered = useMemo(() => {
    if (!report) return []
    if (filter === 'attention') return report.nodes.filter((n) => n.status !== 'exact')
    if (filter === 'fixed') return report.nodes.filter((n) => n.fixed)
    if (filter === 'exact') return report.nodes.filter((n) => n.status === 'exact')
    return report.nodes
  }, [report, filter])

  if (!report) return null

  const total = report.exact + report.approximated + report.rasterized + report.failed
  const badge = FORMAT_BADGE[report.format] ?? report.format.toUpperCase()

  // Build one calm, plain-language fidelity line naming only the non-zero buckets.
  const breakdown: { key: string; label: string; tone: string }[] = []
  if (report.approximated > 0) {
    breakdown.push({ key: 'approx', label: `${report.approximated} approximated`, tone: 'text-[var(--warning)]' })
  }
  if (report.rasterized > 0) {
    breakdown.push({ key: 'rast', label: `${report.rasterized} rasterized`, tone: 'text-[var(--accent)]' })
  }
  if (report.failed > 0) {
    breakdown.push({ key: 'fail', label: `${report.failed} failed`, tone: 'text-[var(--danger)]' })
  }

  const fixedCount = report.nodes.filter((n) => n.fixed).length
  const metaParts: string[] = [report.source]
  if (report.frameIds.length > 0) {
    metaParts.push(report.frameIds.length === 1 ? '1 frame' : `${report.frameIds.length} frames`)
  }
  if (report.tokensImported > 0) {
    metaParts.push(report.tokensImported === 1 ? '1 token' : `${report.tokensImported} tokens`)
  }
  if (report.componentsImported > 0) {
    metaParts.push(report.componentsImported === 1 ? '1 component' : `${report.componentsImported} components`)
  }
  metaParts.push(`${report.elapsedMs} ms`)

  const tabs: { value: Filter; label: string }[] = [
    { value: 'attention', label: `Attention (${attentionCount})` },
    { value: 'all', label: `All (${total})` },
    { value: 'exact', label: `Exact (${report.exact})` },
    ...(fixedCount ? [{ value: 'fixed' as const, label: `Fixed position (${fixedCount})` }] : []),
  ]

  return (
    <>
      <Dialog.Root open={open} onOpenChange={(o) => !o && close()}>
        <Dialog.Portal>
          <Dialog.Overlay className="scrim fixed inset-0 z-40 bg-[rgb(0_0_0/0.26)]" />
          <Dialog.Content
            data-import-report
            aria-describedby={undefined}
            className="pop dialog glass-pop fixed top-1/2 left-1/2 z-50 flex max-h-[min(580px,calc(100vh-64px))] w-[min(480px,calc(100vw-48px))] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden rounded-dialog text-ink outline-none"
          >
            {/* Header: title, one crisp summary sentence, quiet metadata. */}
            <div className="px-6 pt-5 pb-4">
              <div className="flex items-center justify-between gap-3">
                <div className="flex items-center gap-2">
                  <Dialog.Title className="t-dialog-title">Import report</Dialog.Title>
                  <span
                    className="export-badge inline-flex h-[18px] items-center rounded-[5px] px-1.5 font-mono text-[10px] font-medium"
                    title={report.schemaVersion || undefined}
                  >
                    {badge}
                  </span>
                </div>
                <Dialog.Close asChild>
                  <Button variant="ghost" size="sm" icon={I.close} aria-label="Close" />
                </Dialog.Close>
              </div>

              <div className="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1 text-[13px] leading-[18px]">
                <span
                  aria-hidden
                  className={cx(
                    'size-2 shrink-0 rounded-full',
                    report.failed > 0
                      ? 'bg-[var(--danger)]'
                      : attentionCount > 0
                        ? 'bg-[var(--warning)]'
                        : 'bg-[var(--success)]',
                  )}
                />
                <span className="font-medium text-ink tabular-nums">
                  {report.exact} of {total} {total === 1 ? 'layer' : 'layers'} exact
                </span>
                {breakdown.map((b) => (
                  <span key={b.key} className="flex items-center gap-2 tabular-nums">
                    <span className="text-ink-3" aria-hidden>
                      ·
                    </span>
                    <span className={cx('font-medium', b.tone)}>{b.label}</span>
                  </span>
                ))}
              </div>
              <p className="t-secondary mt-1 truncate text-ink-2" title={metaParts.join(' · ')}>
                {metaParts.join(' · ')}
              </p>
            </div>

            {/* Missing fonts: quiet inset action bar, only when needed. */}
            {report.missingFonts.length > 0 && (
              <div className="px-6 pb-4">
                <div className="flex items-center gap-3 rounded-[10px] bg-[var(--accent-subtle)] px-3.5 py-2.5">
                  <div className="min-w-0 flex-1">
                    <p className="t-body font-medium text-ink">
                      {report.missingFonts.length === 1
                        ? `Missing font: ${report.missingFonts[0]?.family}`
                        : `${report.missingFonts.length} missing fonts`}
                    </p>
                    {report.missingFonts.length > 1 && (
                      <p className="t-secondary mt-0.5 truncate text-ink-2">
                        {report.missingFonts.map((f) => f.family).join(', ')}
                      </p>
                    )}
                  </div>
                  <Button size="sm" variant="secondary" onClick={openFonts}>
                    Swap fonts…
                  </Button>
                </div>
              </div>
            )}

            {/* Understated text tabs — no box inside a box. */}
            <div
              role="radiogroup"
              aria-label="Filter layers"
              onKeyDown={radioKeys}
              className="flex items-center gap-5 border-b border-[var(--hairline)] px-6"
            >
              {tabs.map((t) => {
                const on = filter === t.value
                return (
                  // biome-ignore lint/a11y/useSemanticElements: understated text radio tab
                  <button
                    key={t.value}
                    type="button"
                    role="radio"
                    aria-checked={on}
                    tabIndex={on ? 0 : -1}
                    onClick={() => setFilter(t.value)}
                    className={cx(
                      'relative pb-2.5 text-[12.5px] font-medium whitespace-nowrap transition-colors motion',
                      on ? 'text-ink' : 'text-ink-2 hover:text-ink',
                    )}
                  >
                    {t.label}
                    {on && (
                      <span aria-hidden className="absolute right-0 bottom-0 left-0 h-[2px] rounded-full bg-ink" />
                    )}
                  </button>
                )
              })}
            </div>

            {/* Layer list */}
            <div className="min-h-0 flex-1 overflow-y-auto px-3 py-2.5">
              {filter === 'fixed' && (
                <p className="t-secondary px-3 pt-1 pb-2.5 text-ink-2">
                  These ignore Auto Layout in Figma. They stay where they are when the layout around them changes.
                </p>
              )}
              {filtered.length === 0 ? (
                <p className="t-secondary px-3 py-8 text-center text-ink-2">
                  {filter === 'attention' ? 'Every imported layer mapped cleanly.' : 'No layers in this import.'}
                </p>
              ) : (
                <ul aria-label="Imported layers" className="space-y-0.5">
                  {filtered.slice(0, 200).map((item, idx) => (
                    <NodeRow
                      // biome-ignore lint/suspicious/noArrayIndexKey: ordered report rows from one import
                      key={`${item.sourceId}-${idx}`}
                      item={item}
                      showStatus={filter === 'all'}
                      onPick={(id) => {
                        void focusNode(id, report.page)
                        close()
                      }}
                    />
                  ))}
                  {filtered.length > 200 && (
                    <li className="t-secondary px-3 py-2 text-center text-ink-2">
                      Showing first 200 of {filtered.length} layers
                    </li>
                  )}
                </ul>
              )}
            </div>

            {report.warnings.length > 0 && (
              <div className="border-t border-[var(--hairline)] px-6 py-2.5">
                <ul className="space-y-1">
                  {report.warnings.slice(0, 4).map((w, i) => (
                    // biome-ignore lint/suspicious/noArrayIndexKey: fixed warning list
                    <li key={i} className="t-secondary flex items-start gap-2 text-ink-2">
                      <I.alert size={13} className="mt-0.5 shrink-0 text-[var(--warning)]" />
                      <span className="min-w-0 flex-1">{w}</span>
                    </li>
                  ))}
                </ul>
              </div>
            )}

            <div className="flex items-center justify-between gap-3 border-t border-[var(--hairline)] px-6 py-3.5">
              <p className="t-secondary text-ink-2">Select a layer to jump to it.</p>
              <Dialog.Close asChild>
                <Button size="sm" variant="ink">
                  Done
                </Button>
              </Dialog.Close>
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
      <MissingFontsDialog />
    </>
  )
}
