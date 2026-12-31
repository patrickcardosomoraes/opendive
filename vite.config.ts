import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: '127.0.0.1',
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  build: {
    target: 'esnext',
    rollupOptions: {
      input: {
        main: new URL('./index.html', import.meta.url).pathname,
        overlay: new URL('./overlay.html', import.meta.url).pathname,
      },
    },
  },
});
