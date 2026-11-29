import { test, expect, type Page } from '@playwright/test'

test.skip(process.env.NOAR_E2E_WRITES !== '1', 'Requires runner-owned disposable staging.')
test.use({ storageState: process.env.NOAR_E2E_STATE_PATH })

async function headers(page: Page) {
    return { Authorization: `Bearer ${await page.evaluate(() => localStorage.getItem('token'))}` }
}

async function savedExtras(page: Page) {
    const response = await page.request.get('/api/playout/config/1', { headers: await headers(page) })
    expect(response.ok()).toBeTruthy()

    return (await response.json()).extra_outputs as Record<string, unknown>[]
}

/** Takes the extra outputs off through the API, whatever the page shows. */
async function clearExtras(page: Page) {
    const config = await (await page.request.get('/api/playout/config/1', { headers: await headers(page) })).json()
    config.extra_outputs = []
    const response = await page.request.put('/api/playout/config/1', { headers: await headers(page), data: config })
    expect(response.ok(), await response.text()).toBeTruthy()
}

async function save(page: Page) {
    const saved = page.waitForResponse(
        (response) => response.url().endsWith('/api/playout/config/1') && response.request().method() === 'PUT',
    )
    await page.getByRole('button', { name: 'Save', exact: true }).click()

    return saved
}

test('extra outputs are added next to the main output, checked and saved', async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('language', 'en'))
    await page.goto('/configure/output?channel=1')
    const section = page
        .locator('section')
        .filter({ has: page.getByRole('heading', { name: 'Extra outputs', exact: true }) })
    await expect(section.getByText('No extra outputs.')).toBeVisible()
    await expect(section.getByRole('status')).toHaveText('The channel encodes the program once')
    const outputs = section.getByRole('listitem')

    try {
        // An SRT output on the main encoding, marking the ad breaks.
        await section.getByRole('button', { name: 'Add an output', exact: true }).click()
        const srt = outputs.nth(0)
        await srt.getByLabel('Name', { exact: true }).fill('Backup SRT')
        await expect(srt.getByLabel('Type')).toHaveValue('srt')
        await srt.getByLabel('Server address', { exact: true }).fill('srt://127.0.0.1:9000?mode=caller')
        await srt.getByRole('switch', { name: 'Mark the ad breaks (SCTE-35)' }).check()

        // An HLS output with its own, smaller encoding: one more encode.
        await section.getByRole('button', { name: 'Add an output', exact: true }).click()
        const web = outputs.nth(1)
        await web.getByLabel('Name', { exact: true }).fill('Web')
        await web.getByLabel('Type').selectOption('hls')
        await web.getByLabel('Folder', { exact: true }).fill('web')
        await expect(web.getByText(/\/public\/1\/web\/stream\.m3u8$/)).toBeVisible()
        await web.getByRole('radio', { name: 'Its own', exact: true }).check()
        await web.getByLabel('Resolution').selectOption('640x360')
        await expect(section.getByRole('status')).toHaveText('The channel encodes the program 2 times')

        // RTMP carries no SCTE-35: the page does not offer it.
        await section.getByRole('button', { name: 'Add an output', exact: true }).click()
        const rtmp = outputs.nth(2)
        await rtmp.getByLabel('Name', { exact: true }).fill('YouTube')
        await rtmp.getByLabel('Type').selectOption('rtmp')
        await rtmp.getByLabel('Server address', { exact: true }).fill('rtmp://127.0.0.1/live/key')
        await expect(rtmp.getByRole('switch', { name: 'Mark the ad breaks (SCTE-35)' })).toHaveCount(0)

        expect((await save(page)).ok()).toBeTruthy()
        await page.reload()
        await expect(outputs).toHaveCount(3)
        await expect(outputs.nth(1).getByLabel('Folder', { exact: true })).toHaveValue('web')
        const extras = await savedExtras(page)
        expect(extras.map((extra) => extra.label)).toEqual(['Backup SRT', 'Web', 'YouTube'])
        expect(extras[0]).toMatchObject({ mode: 'stream', stream_type: 'srt', scte35: true, own_encoding: false })
        expect(extras[1]).toMatchObject({ mode: 'hls', hls_folder: 'web', own_encoding: true, width: 640, height: 360 })
        expect(extras[2]).toMatchObject({ mode: 'stream', stream_type: 'rtmp', scte35: false })

        // The main HLS output's folder is refused, and nothing is saved.
        await outputs.nth(1).getByLabel('Folder', { exact: true }).fill('live')
        expect((await save(page)).status()).toBe(400)
        await expect(page.getByText(/belongs to the main output/)).toBeVisible()
        expect((await savedExtras(page))[1]).toMatchObject({ hls_folder: 'web' })
        // Removed on the page and saved, they go.
        await page.reload()
        for (let left = 3; left > 0; left--) {
            await outputs
                .first()
                .getByRole('button', { name: /^Remove / })
                .click()
        }
        await expect(section.getByText('No extra outputs.')).toBeVisible()
        expect((await save(page)).ok()).toBeTruthy()
        expect(await savedExtras(page)).toEqual([])
    } finally {
        // Leave the channel as it was for the other tests.
        await clearExtras(page)
    }
})
