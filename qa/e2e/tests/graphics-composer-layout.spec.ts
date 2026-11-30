import { test, expect, type Page } from '@playwright/test'

test.skip(process.env.NOAR_E2E_WRITES !== '1', 'Requires runner-owned disposable staging.')
test.use({ storageState: process.env.NOAR_E2E_STATE_PATH })

async function addTextLayer(page: Page) {
    await page.getByRole('button', { name: 'Add layer', exact: true }).click()
    await page
        .getByRole('group', { name: 'Layer type', exact: true })
        .getByRole('button', { name: 'Text', exact: true })
        .click()
}

async function canvasHeight(page: Page) {
    const frame = await page.locator('.composer-canvas').boundingBox()
    expect(frame).toBeTruthy()

    return frame!.height
}

// On a wide screen the editor fits the window: the timeline under the preview
// scrolls its rows, so adding layers never makes the preview smaller.
test('adding layers keeps the Composer preview the same size', async ({ page }) => {
    // Leaving an unsaved draft for the next window size asks first.
    page.on('dialog', (dialog) => dialog.accept())
    for (const viewport of [
        { width: 1440, height: 900 },
        { width: 1280, height: 720 },
    ]) {
        await page.setViewportSize(viewport)
        await page.goto('/graphics/composer?channel=1')
        await addTextLayer(page)
        const before = await canvasHeight(page)
        expect(before).toBeGreaterThan(160)

        for (let count = 2; count <= 12; count++) {
            await addTextLayer(page)
        }
        const timeline = page.getByRole('region', { name: 'Timeline', exact: true })
        // One row per layer, each a button that selects its layer.
        const rows = timeline.locator('button[aria-pressed]')
        await expect(rows).toHaveCount(12)

        const size = `${viewport.width}x${viewport.height}`
        expect(Math.abs((await canvasHeight(page)) - before), `preview height at ${size}`).toBeLessThanOrEqual(1)
        // The rows scroll inside the timeline, and the page itself does not.
        expect(await timeline.evaluate((element) => element.scrollHeight > element.clientHeight)).toBe(true)
        expect(await page.evaluate(() => document.documentElement.scrollHeight <= innerHeight + 1)).toBe(true)
        // The first layer's row is still reachable by scrolling the timeline.
        const first = rows.first()
        await first.scrollIntoViewIfNeeded()
        await first.click()
        await expect(first).toHaveAttribute('aria-pressed', 'true')
        expect(Math.abs((await canvasHeight(page)) - before)).toBeLessThanOrEqual(1)
    }
})
