import { fileURLToPath, URL } from 'node:url'

import { defineConfig } from 'vitest/config'

// Unit tests of the interface's own logic, run by Node without a browser
// (`npm run test:unit`). What the pages do in a browser is tested in qa/e2e.
export default defineConfig({
    resolve: {
        alias: {
            '@': fileURLToPath(new URL('./frontend/src', import.meta.url)),
        },
    },
    test: {
        include: ['frontend/src/**/__tests__/*.spec.ts'],
        environment: 'node',
    },
})
