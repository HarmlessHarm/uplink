import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// Tauri loads the built files from dist/; `tauri dev` uses the dev server on :5175.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5175, strictPort: true },
  build: { target: 'es2021', outDir: 'dist', emptyOutDir: true },
});
