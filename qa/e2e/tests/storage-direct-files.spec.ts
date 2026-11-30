import { copyFileSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { test, expect } from '@playwright/test'

test.skip(process.env.NOAR_E2E_WRITES !== '1', 'Requires runner-owned disposable staging.')
test.use({ storageState: process.env.NOAR_E2E_STATE_PATH })

// Files copied straight into the media folder, not uploaded through Storage:
// one that cannot be read and one of a type the channel does not accept used
// to be left out of the list, so they could not even be deleted from it.
test('files put straight into the media folder show in Storage, with why they cannot air', async ({ page }) => {
    // The runner's staging data, as the server sees it from inside or outside a container.
    const media = join(dirname(process.env.NOAR_E2E_STATE_PATH!), 'data', 'media')
    const folder = join(media, 'e2e-direct')
    mkdirSync(folder, { recursive: true })
    writeFileSync(join(folder, 'broken.mp4'), 'not a video')
    copyFileSync(join(media, 'e2e-clip.mp4'), join(folder, 'camera.mov'))
    copyFileSync(join(media, 'e2e-clip.mp4'), join(folder, 'good.mp4'))

    try {
        await page.addInitScript(() => localStorage.setItem('storage-view', 'videos'))
        await page.goto('/media?channel=1&path=e2e-direct')
        const row = (name: string) => page.getByRole('row').filter({ hasText: name })

        await expect(row('good.mp4')).toBeVisible()
        await expect(row('broken.mp4')).toContainText('Cannot be read')
        await expect(row('camera.mov')).toContainText('.mov not accepted')
        // Only the readable video of an accepted type counts as a video.
        await expect(page.getByRole('button', { name: /^Videos\s*1$/ })).toBeVisible()
        await page.screenshot({ path: join(dirname(process.env.NOAR_E2E_STATE_PATH!), 'storage-direct-files.png') })

        // The broken file can be deleted from Storage.
        await row('broken.mp4').getByRole('button', { name: 'Delete broken.mp4', exact: true }).click()
        const removed = page.waitForResponse(
            (response) => response.url().endsWith('/api/file/1/remove') && response.request().method() === 'POST',
        )
        await page.getByRole('dialog').getByRole('button', { name: 'Delete', exact: true }).click()
        expect((await removed).ok()).toBeTruthy()
        await expect(row('broken.mp4')).toHaveCount(0)

        // Admins are pointed to where the type is accepted.
        await row('camera.mov').getByRole('link', { name: 'Accept this type', exact: true }).click()
        await expect(page).toHaveURL(/\/configure\/media\?channel=1/)
    } finally {
        rmSync(folder, { recursive: true, force: true })
    }
})
