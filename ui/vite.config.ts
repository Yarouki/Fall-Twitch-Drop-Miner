import { fileURLToPath, URL } from 'node:url';

import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig, lazyPlugins } from 'vite-plus';

export default defineConfig({
    // Tauri prints its own output in the same terminal, so Vite must not wipe it.
    clearScreen: false,
    // TAURI_ENV_* carries the target platform and debug flag into the bundle.
    envPrefix: ['VITE_', 'TAURI_ENV_'],
    // The `@/` prefix tsconfig.json declares, so the type checker and the
    // bundler resolve an import to the same file.
    resolve: {
        alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
    },
    build: {
        // WebView2 is evergreen, and app.css already needs Chromium 123 for
        // light-dark(), so a lower target would only add transforms.
        target: 'chrome123',
        rolldownOptions: {
            output: {
                // Libraries change on an upgrade and the pages change every
                // release, so each sits in its own chunk.
                codeSplitting: {
                    groups: [
                        { name: 'react', test: /node_modules[\\/](react|react-dom|scheduler)[\\/]/, priority: 30 },
                        { name: 'ui-sdk', test: /node_modules[\\/]@ui-sdk[\\/]/, priority: 20 },
                        { name: 'vendor', test: /node_modules/, priority: 10, maxSize: 250000 },
                    ],
                },
            },
        },
    },
    lint: {
        ignorePatterns: ['public/**', 'dist/**'],
        plugins: ['react', 'jsx-a11y', 'import'],
        rules: { 'react/rules-of-hooks': 'error' },
        options: { denyWarnings: true, typeAware: true, typeCheck: true },
    },
    fmt: {
        printWidth: 120,
        tabWidth: 4,
        singleQuote: true,
        ignorePatterns: ['**/*.md', 'dist/**'],
    },
    plugins: lazyPlugins(() => [react({ compiler: true }), tailwindcss()]),
    // Tauri's dev window loads this exact address, so the port may not move.
    server: {
        host: 'localhost',
        port: 5173,
        strictPort: true,
        watch: { ignored: ['**/src-tauri/**'] },
    },
});
