import path from 'node:path'
import { defineConfig, type Plugin } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

/**
 * Strips legacy `.woff` and `.ttf` fallback font URLs from `katex.min.css`, keeping only
 * `.woff2` (natively supported by WebKitGTK, Chromium, Firefox & Safari) — trims ~800 KB
 * (39 redundant font files) out of `webui/dist` and the embedded Rust binary.
 */
function stripLegacyKatexFontsPlugin(): Plugin {
  return {
    name: 'zenko-strip-legacy-katex-fonts',
    enforce: 'pre',
    transform(code, id) {
      if (!id.includes('katex') || !id.endsWith('.css')) return null
      const cleaned = code
        .replace(/,url\(fonts\/[^)]+\.woff\)\s*format\("woff"\)/g, '')
        .replace(/,url\(fonts\/[^)]+\.ttf\)\s*format\("truetype"\)/g, '')
      return { code: cleaned, map: null }
    },
  }
}

export default defineConfig({
  plugins: [stripLegacyKatexFontsPlugin(), react(), tailwindcss()],
  resolve: {
    dedupe: ['katex'],
    alias: [
      { find: /^lucide-react$/, replacement: path.resolve(__dirname, './src/lib/themed-lucide.tsx') },
      // Force nested mermaid/node_modules/katex to share the single top-level katex chunk (-256 KB)
      { find: /^katex$/, replacement: path.resolve(__dirname, './node_modules/katex/dist/katex.mjs') },
      { find: '@', replacement: path.resolve(__dirname, './src') },
    ],
  },
  server: {
    proxy: {
      '/api': 'http://127.0.0.1:7878',
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false,
    chunkSizeWarningLimit: 700,
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (
            id.includes('node_modules/react/') ||
            id.includes('node_modules/react-dom/') ||
            id.includes('node_modules/scheduler/')
          ) {
            return 'vendor-react'
          }
          if (id.includes('node_modules/radix-ui') || id.includes('node_modules/@radix-ui')) {
            return 'vendor-radix'
          }
          if (id.includes('node_modules/echarts') || id.includes('node_modules/zrender')) {
            return 'vendor-echarts'
          }
          if (id.includes('node_modules/prism-react-renderer')) {
            return 'vendor-prism'
          }
          if (id.includes('node_modules/motion-brew')) {
            return 'vendor-motion-brew'
          }
          if (id.includes('node_modules/motion') || id.includes('node_modules/framer-motion')) {
            return 'vendor-motion'
          }
          if (
            id.includes('node_modules/react-markdown') ||
            id.includes('node_modules/remark-') ||
            id.includes('node_modules/micromark') ||
            id.includes('node_modules/mdast-') ||
            id.includes('node_modules/hast-') ||
            id.includes('node_modules/unified')
          ) {
            return 'vendor-markdown'
          }
          if (id.includes('src/lib/icon-packs')) {
            return 'zenko-icon-packs'
          }
          return undefined
        },
      },
    },
  },
})
