// SPDX-License-Identifier: AGPL-3.0-only
/** Goes to a layer on any page of the open project: selects it and brings it into view. */

import { useDoc } from '../doc/store'
import { zoomToIds } from './commands'
import { useSel } from './selection'

export async function reveal(page: string, frame: string, layer = frame) {
  const doc = useDoc.getState()
  if (doc.pageId !== page) await doc.switchPage(page)
  // The page's layers may still be arriving.
  for (let i = 0; i < 20 && !useDoc.getState().nodes.has(frame); i++) await new Promise((r) => setTimeout(r, 75))
  const { nodes } = useDoc.getState()
  const id = nodes.has(layer) ? layer : frame
  if (!nodes.has(id)) return
  useSel.getState().set([id])
  requestAnimationFrame(() => zoomToIds([id]))
}
