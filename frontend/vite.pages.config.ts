import { fileURLToPath, URL } from 'node:url'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

// Pages 体验页：root 在 playground，产物给 GitHub Actions 部署。
export default defineConfig({
  root: fileURLToPath(new URL('./playground', import.meta.url)),
  base: '/shanhe-captcha/',
  plugins: [vue()],
  build: {
    outDir: fileURLToPath(new URL('./playground-dist', import.meta.url)),
    emptyOutDir: true,
    sourcemap: false,
    target: 'es2019',
  },
})