// SPDX-License-Identifier: AGPL-3.0-only
/** State for the Import report and Missing-font swap dialogs (step 13, D-176). */

import { create } from 'zustand'
import type { ImportReport } from '../bindings'

interface ImportReportStore {
  report: ImportReport | null
  open: boolean
  fontsOpen: boolean
  show: (report: ImportReport) => void
  setReport: (report: ImportReport) => void
  close: () => void
  openFonts: () => void
  closeFonts: () => void
}

export const useImportReport = create<ImportReportStore>((set) => ({
  report: null,
  open: false,
  fontsOpen: false,
  show: (report) => set({ report, open: true, fontsOpen: false }),
  setReport: (report) => set({ report }),
  close: () => set({ open: false }),
  openFonts: () => set({ fontsOpen: true }),
  closeFonts: () => set({ fontsOpen: false }),
}))
