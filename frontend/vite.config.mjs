import { defineConfig } from 'vitest/config';
import { transformWithEsbuild } from 'vite';
import preact from '@preact/preset-vite';
import { visualizer } from 'rollup-plugin-visualizer';

const isAnalyze = process.env.ANALYZE === 'true';
const apiTarget = process.env.VITE_API_TARGET || 'http://localhost:8080';

export default defineConfig(({ mode }) => {
  const isTest = mode === 'test';
  return {
  plugins: [
    {
      name: 'treat-js-files-as-jsx',
      enforce: 'pre',
      async transform(code, id) {
        if (!/[/\\]src[/\\].*\.js$/.test(id)) {
          return null;
        }
        return transformWithEsbuild(code, id, {
          loader: 'jsx',
          jsx: 'automatic',
        });
      },
    },
    preact({ reactAliasesEnabled: !isTest }),
    ...(isAnalyze
      ? [
          visualizer({
            filename: 'build/stats.html',
            gzipSize: true,
            brotliSize: true,
            template: 'treemap',
          }),
        ]
      : []),
  ],
  resolve: {
    dedupe: ['preact', 'preact/hooks', 'preact/compat', 'preact/jsx-runtime', 'preact/test-utils'],
    ...(isTest ? { conditions: ['import', 'module', 'default'] } : {}),
    alias: isTest
      ? [
          { find: /^@testing-library\/react$/, replacement: '@testing-library/preact' },
          { find: /^use-sync-external-store\/shim$/, replacement: 'preact/compat' },
        ]
      : {
          react: 'preact/compat',
          'react-dom/client': 'preact/compat/client',
          'react-dom': 'preact/compat',
          'react/jsx-runtime': 'preact/jsx-runtime',
          'react/jsx-dev-runtime': 'preact/jsx-runtime',
        },
  },
  envPrefix: ['VITE_', 'REACT_APP_'],
  define: isTest ? undefined : {
    global: 'globalThis',
  },
  optimizeDeps: {
    esbuildOptions: {
      loader: {
        '.js': 'jsx',
      },
    },
  },
  build: {
    outDir: 'build',
    assetsDir: 'static',
    sourcemap: false,
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (!id.includes('node_modules')) return;
          if (id.includes('/react/') || id.includes('\\react\\')
              || id.includes('/react-dom/') || id.includes('\\react-dom\\')
              || id.includes('/preact/') || id.includes('\\preact\\')
              || id.includes('/react-router-dom/') || id.includes('\\react-router-dom\\')
              || id.includes('/react-router/') || id.includes('\\react-router\\')
              || id.includes('/scheduler/') || id.includes('\\scheduler\\')) {
            return 'vendor-react';
          }
          if (id.includes('framer-motion')) {
            return 'vendor-motion';
          }
          if (id.includes('lucide-react')) {
            return 'vendor-icons';
          }
        },
      },
    },
  },
  server: {
    port: 3000,
    strictPort: true,
    proxy: {
      '/api': {
        target: apiTarget,
        changeOrigin: true,
      },
      '/ws': {
        target: apiTarget,
        ws: true,
        changeOrigin: true,
      },
      '/swagger-ui': {
        target: apiTarget,
        changeOrigin: true,
      },
      '/v3': {
        target: apiTarget,
        changeOrigin: true,
      },
    },
  },
  test: {
    globals: true,
    environment: 'jsdom',
    setupFiles: './src/setupTests.js',
    include: ['src/**/*.{test,spec}.{js,jsx,ts,tsx}'],
    exclude: ['node_modules/**', 'e2e/**', 'build/**'],
    css: true,
    server: {
      deps: {
        inline: [/swr/, /use-sync-external-store/],
      },
    },
  },
  };
});
