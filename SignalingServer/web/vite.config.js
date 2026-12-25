import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import { MARKA_ADI } from './src/marka.js'

export default defineConfig({
  plugins: [vue(), { name: 'marka', transformIndexHtml: html => html.replace('%MARKA%', MARKA_ADI) }],
  base: '/admin/',
  server: {
    proxy: {
      '/v1': 'http://localhost:8000'
    }
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true
  }
})
