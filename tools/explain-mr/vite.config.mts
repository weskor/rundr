import { fileURLToPath } from 'node:url';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

// Renderer only. Main, preload and the CLI are esbuild bundles (build.mjs).
export default defineConfig({
  root: fileURLToPath(new URL('./src/renderer', import.meta.url)),
  base: './', // the window loads dist/renderer/index.html from disk
  plugins: [react()],
  build: {
    outDir: fileURLToPath(new URL('./dist/renderer', import.meta.url)),
    emptyOutDir: true,
    target: 'chrome140',
    sourcemap: true,
    assetsInlineLimit: 0, // fonts stay files: the CSP allows no data: fonts
    chunkSizeWarningLimit: 2000,
  },
});
