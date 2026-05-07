import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import path from 'path';

// Vite output goes directly into the Rust crate's `static/` directory
// so `rust-embed` picks the build artifacts up at compile time. The
// stub `index.html.stub` lives next to the build output and is
// excluded from rust-embed via the explicit folder = "static/" with
// the actual files only present after a build.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  build: {
    outDir: path.resolve(__dirname, '../static'),
    emptyOutDir: false, // preserve the stub
  },
  server: {
    // Dev mode proxies /api → the Rust server on :7676 so React hot-
    // reload works without CORS gymnastics. Override the target via
    // VITE_API_TARGET env var if you boot the binary on a different
    // port.
    proxy: {
      '/api': {
        target: process.env.VITE_API_TARGET || 'http://127.0.0.1:7676',
        changeOrigin: false,
      },
    },
  },
});
