// SPDX-License-Identifier: AGPL-3.0-only
/**
 * The one-line notice `useDoc().say()` raises (D-202): "Backed up …", "Could not open the
 * project: …". It sits at the bottom centre of the window, above the canvas toolbar, on the home
 * screen and in projects alike; errors are announced at once, other notices politely. A click
 * dismisses it; it leaves on its own after four seconds.
 */

import { useDoc } from '../doc/store'
import { I } from '../ui/icons'

export function Notice() {
  const toast = useDoc((s) => s.toast)
  if (!toast) return null
  const error = toast.tone === 'error'
  return (
    <div className="pointer-events-none fixed inset-x-0 bottom-[88px] z-[60] flex justify-center px-6">
      <button
        key={toast.id}
        type="button"
        role={error ? 'alert' : 'status'}
        aria-live={error ? 'assertive' : 'polite'}
        data-notice={toast.tone}
        onClick={() => useDoc.setState({ toast: null })}
        data-state="open"
        className="notice pop glass-pop pointer-events-auto flex max-w-[min(560px,100%)] items-center gap-2.5 rounded-full py-2 pr-4 pl-3 text-left text-ink"
      >
        {error ? (
          <I.alert size={15} className="shrink-0 text-danger" />
        ) : (
          <I.check size={15} className="shrink-0 text-accent" />
        )}
        <span className="t-body line-clamp-2">{toast.text}</span>
      </button>
    </div>
  )
}
