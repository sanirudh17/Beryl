// SPDX-License-Identifier: AGPL-3.0-only
import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'
import pkg from './package.json' with { type: 'json' }

const host = process.env.TAURI_DEV_HOST
const devPort = Number(process.env.BERYL_DEV_PORT ?? 5180)

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  // The speech model needs only the plain engine (14 MB), not the one with WebGPU (27 MB).
  resolve: { alias: { 'onnxruntime-web/webgpu': 'onnxruntime-web/wasm' } },
  worker: { format: 'es' },
  server: {
    port: devPort,
    strictPort: true,
    host: host || false,
    watch: { ignored: ['**/src-tauri/**', '**/_refs/**', '**/target/**', '**/docs/**'] },
  },
  // Only the app's own entry: the study material in _refs/ is never part of the build.
  optimizeDeps: { entries: ['index.html'] },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  // One version for the app: package.json (tauri.conf.json reads it too).
  define: { 'import.meta.env.VITE_APP_VERSION': JSON.stringify(pkg.version) },
  // No source maps in the build: they would ship inside the installed app (about 4 MB) and help no one there.
  build: { target: 'chrome120', sourcemap: false },
})
