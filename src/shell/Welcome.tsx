// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The empty-canvas welcome: what Beryl is for and the first move, in the canvas's own centre.
 * Every action here works today; it gives way once the page has content (step 2).
 */

import { useState } from 'react'
import { useSettings } from '../state/settings'
import { useUi } from '../state/ui'
import { I, type IconType } from '../ui/icons'
import { Button, Kbd } from '../ui/kit'

function Start({
  icon: Icon,
  label,
  keys,
  onClick,
}: {
  icon: IconType
  label: string
  keys: string
  onClick: () => void
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="welcome-card group flex h-9 items-center gap-2 rounded-full pr-1.5 pl-3 text-[13px] font-medium text-ink"
    >
      <Icon size={15} className="text-ink-2 transition-colors motion group-hover:text-accent" />
      {label}
      <Kbd className="ml-1">{keys}</Kbd>
    </button>
  )
}

export function Welcome() {
  const { setTool, setPaletteOpen, openSettings, setDraft } = useUi()
  const update = useSettings((s) => s.update)
  const [text, setText] = useState('')

  const ask = () => {
    setDraft(text.trim())
    update((s) => ({ ...s, panels: { ...s.panels, dock: { ...s.panels.dock, open: true, mode: 'docked' } } }))
  }

  return (
    <div className="welcome-in pointer-events-auto w-[560px] max-w-full">
      <h1 className="welcome-title text-center text-ink">What are we designing today?</h1>
      <p className="welcome-sub t-body mx-auto mt-2 max-w-[44ch] text-center text-ink-2">
        Describe it to an agent and watch it build layer by layer, or draw it yourself. You can edit everything by hand.
      </p>

      <form
        className="composer mt-6 flex items-end gap-2 rounded-[14px] p-2 pl-3.5"
        onSubmit={(e) => {
          e.preventDefault()
          ask()
        }}
      >
        <I.sparkles size={18} className="mb-[7px] text-accent" />
        <textarea
          rows={1}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault()
              ask()
            }
          }}
          aria-label="Describe what to design"
          placeholder="A dark pricing page, three tiers…"
          className="t-body max-h-28 min-h-8 flex-1 resize-none overflow-hidden bg-transparent py-[7px] text-[14px] text-ink outline-none placeholder:text-ink-3"
        />
        <Button variant="ink" size="md" type="submit">
          Ask an agent
        </Button>
      </form>

      <div className="welcome-starts mt-5 flex flex-wrap items-center justify-center gap-2">
        <Start icon={I.frame} label="Draw a frame" keys="F" onClick={() => setTool('frame')} />
        <Start icon={I.command} label="Find a command" keys="Ctrl K" onClick={() => setPaletteOpen(true)} />
        <Start icon={I.paint} label="Appearance" keys="Ctrl ," onClick={() => openSettings('appearance')} />
      </div>
    </div>
  )
}
