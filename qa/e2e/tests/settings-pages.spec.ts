import { test, expect, type Page } from '@playwright/test'

test.skip(process.env.NOAR_E2E_WRITES !== '1', 'Requires runner-owned disposable staging.')
test.use({ storageState: process.env.NOAR_E2E_STATE_PATH })

async function headers(page: Page) {
    return { Authorization: `Bearer ${await page.evaluate(() => localStorage.getItem('token'))}` }
}

async function config(page: Page) {
    const response = await page.request.get('/api/playout/config/1', { headers: await headers(page) })
    expect(response.ok()).toBeTruthy()

    return await response.json()
}

async function channel(page: Page) {
    const response = await page.request.get('/api/channel/1', { headers: await headers(page) })
    expect(response.ok()).toBeTruthy()

    return await response.json()
}

async function save(page: Page) {
    const saved = page.waitForResponse(
        (response) => response.url().endsWith('/api/playout/config/1') && response.request().method() === 'PUT',
    )
    await page.getByRole('button', { name: /^Save/ }).click()

    return saved
}

test('settings pages are where they are looked for, and old addresses still open', async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('language', 'en'))
    const menu = page.getByRole('complementary', { name: /settings/i })

    // Playlist and storage, and Advanced, are gone: their addresses open Programming.
    for (const old of ['/configure/playlist', '/configure/advanced']) {
        await page.goto(`${old}?channel=1`)
        await expect(page).toHaveURL(/\/configure\/programming\?channel=1/)
        await expect(page.getByRole('heading', { name: 'Programming', level: 1 })).toBeVisible()
    }
    for (const name of ['Playlist and storage', 'Advanced']) {
        await expect(menu.getByRole('link', { name, exact: true })).toHaveCount(0)
    }
    for (const name of ['Programming', 'Media', 'Channels']) {
        await expect(menu.getByRole('link', { name, exact: true })).toBeVisible()
    }

    // The sync with the clock is with the rest of the programming.
    const before = await config(page)
    await expect(page.getByRole('heading', { name: 'Sync with the clock' })).toBeVisible()
    await page.getByLabel('Limit').fill(String(before.general.stop_threshold + 7))
    expect((await save(page)).ok()).toBeTruthy()
    expect((await config(page)).general.stop_threshold).toBe(before.general.stop_threshold + 7)

    // Media keeps the channel's own list next to the configuration: one save keeps both.
    const channelBefore = await channel(page)
    await page.goto('/configure/media?channel=1')
    await expect(page.getByRole('heading', { name: 'Media', level: 1 })).toBeVisible()
    await page.getByRole('textbox', { name: 'add' }).fill('mxf')
    await page.getByRole('textbox', { name: 'add' }).press('Enter')
    await page.getByLabel('Other files listed').fill('srt, txt')
    await page.getByLabel('Other files listed').blur()
    const channelSaved = page.waitForResponse(
        (response) => response.url().endsWith('/api/channel/1') && response.request().method() === 'PATCH',
    )
    expect((await save(page)).ok()).toBeTruthy()
    expect((await channelSaved).ok()).toBeTruthy()
    expect((await config(page)).storage.extensions).toContain('mxf')
    expect((await channel(page)).extra_extensions).toBe('srt,txt')

    // The silence warning is with the audio, what the log shows on the Log page,
    // the external task with the external control, and the folders with the channels.
    await page.goto('/configure/audio?channel=1')
    await expect(page.getByRole('switch', { name: 'Warn about silence' })).toBeVisible()
    await page.goto('/configure/logging?channel=1')
    await expect(page.getByRole('heading', { name: 'What the log shows' })).toBeVisible()
    await page.goto('/configure/remote?channel=1#task')
    await expect(page.getByRole('tab', { name: /^External task/ })).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByLabel('Program', { exact: true })).toBeVisible()
    await page.goto('/configure/channels?channel=1')
    await expect(page.getByRole('heading', { name: 'Channels', level: 1 })).toBeVisible()
    await expect(page.getByLabel('Media', { exact: true })).toHaveValue(channelBefore.storage)
    await page.goto('/configure/general?channel=1')
    await expect(page.getByLabel('Media', { exact: true })).toHaveCount(0)

    // Leave the channel as it was for the other tests.
    const restored = await config(page)
    restored.general.stop_threshold = before.general.stop_threshold
    restored.storage.extensions = before.storage.extensions
    const configResponse = await page.request.put('/api/playout/config/1', {
        headers: await headers(page),
        data: restored,
    })
    expect(configResponse.ok(), await configResponse.text()).toBeTruthy()
    const channelResponse = await page.request.patch('/api/channel/1', {
        headers: await headers(page),
        data: channelBefore,
    })
    expect(channelResponse.ok(), await channelResponse.text()).toBeTruthy()
})
