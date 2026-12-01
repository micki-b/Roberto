import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// The development window talks to the engine through this proxy, which adds
// the token that scripts/dev.mjs gave both.
const token = process.env.REDACTOR_TOKEN ?? ''
const port = process.env.REDACTOR_PORT ?? '4517'

export default defineConfig({
  plugins: [react()],
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
    proxy: {
      '/api': {
        target: `http://127.0.0.1:${port}`,
        changeOrigin: true,
        headers: { 'x-redactor-token': token },
      },
    },
  },
  build: { assetsInlineLimit: 0 },
})
