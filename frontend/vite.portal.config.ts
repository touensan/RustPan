import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import path from 'node:path'

export default defineConfig({
  root: path.resolve(__dirname, 'portal'),
  base: '/portal/',
  publicDir: false,
  plugins: [vue()],
  resolve: { alias: { '@': path.resolve(__dirname, 'src') } },
  build: { outDir: '../dist/portal', emptyOutDir: true, sourcemap: false, chunkSizeWarningLimit: 1800 },
  server: { host: '127.0.0.1', port: 5174, proxy: { '/api': 'http://127.0.0.1:5579', '/v': 'http://127.0.0.1:5579', '/d': 'http://127.0.0.1:5579', '/o': 'http://127.0.0.1:5579' } }
})
