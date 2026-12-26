import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
import { resolve } from 'path';

export default defineConfig(({ mode }) => ({
  plugins: [
    vue({
      template: {
        transformAssetUrls: {
          includeAbsolute: false,
        },
      },
    }),
  ],
  base: './',
  root: resolve(__dirname),
  esbuild: {
    // Mantener console.* para que tauri-plugin-log (attachConsole) capture errores y watchdogs en zenit.log
    drop: ['debugger'],
  },
  build: {
    outDir: 'dist_app',
    emptyOutDir: true,
    rollupOptions: {
      input: {
        main: resolve(__dirname, 'index.html'),
        return: resolve(__dirname, 'return.html'),
      },
    },
  },
  resolve: {
    alias: {
      '@': resolve(__dirname, './src'),
      ...(mode === 'test' ? { '/assets': resolve(__dirname, './public/assets') } : {}),
    },
  },
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  test: {
    environment: 'happy-dom',
    environmentOptions: {
      happyDOM: {
        url: 'http://localhost:3000'
      }
    }
  },
}));
