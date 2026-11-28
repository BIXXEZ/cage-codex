import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [react()],
  server: {
    port: 5173,
    strictPort: true,
    proxy: {
      '/api': 'http://127.0.0.1:17420',
      '/v1': 'http://127.0.0.1:17420',
      '/diag': 'http://127.0.0.1:17420',
      '/ws': { target: 'ws://127.0.0.1:17420', ws: true },
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
});
