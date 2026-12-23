import { randomBytes } from 'node:crypto'
import { test, expect, type Page } from '@playwright/test'

test.skip(process.env.NOAR_E2E_WRITES !== '1', 'Run with run_staging.py for disposable authenticated tests.')
test.use({ storageState: process.env.NOAR_E2E_STATE_PATH })

async function adminHeaders(page: Page) {
    await page.goto('/')
    const token = await page.evaluate(() => localStorage.getItem('token'))

    return { Authorization: `Bearer ${token}` }
}

const pageScroll = (page: Page) => page.evaluate(() => document.documentElement.scrollHeight - innerHeight)

test('the Player shows the day playlist under the air and fits a wide window', async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('language', 'en'))
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto('/player?channel=1')

    const playlist = page.getByRole('region', { name: 'Playlist', exact: true })
    await expect(playlist).toBeVisible()
    await expect(page.getByRole('complementary', { name: 'Library', exact: true })).toBeVisible()
    await expect(page.getByRole('region', { name: 'Playout controls', exact: true })).toBeVisible()
    await expect(page.getByTestId('playlist-locked')).toHaveCount(0)

    // The page fits the window: the playlist sits inside it and the page does not scroll.
    expect(await pageScroll(page)).toBeLessThanOrEqual(1)
    const box = await playlist.boundingBox()
    expect(box!.y + box!.height).toBeLessThanOrEqual(900)
    expect(box!.height).toBeGreaterThan(200)

    // On a narrower window the cards stack and the page scrolls to the playlist.
    await page.setViewportSize({ width: 1024, height: 768 })
    expect(await pageScroll(page)).toBeGreaterThan(0)
    await playlist.scrollIntoViewIfNeeded()
    await expect(playlist).toBeInViewport()
})

test('a padlock locks the controls under a frost, and the Controls locked badge unlocks them', async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('language', 'en'))
    await page.goto('/player?channel=1')
    const controls = page.getByRole('region', { name: 'Playout controls', exact: true })
    const padlock = controls.getByRole('button', { name: 'Lock the controls', exact: true })
    const badge = controls.getByRole('button', { name: /^Controls locked/ })
    const restart = controls.getByRole('button', { name: 'Restart', exact: true })

    // Stopped, the controls start unlocked; the padlock's hint says what it does.
    await expect(padlock).toHaveAttribute('title', /stray click/)
    await padlock.click()
    await expect(badge).toBeVisible()
    await expect(padlock).toHaveCount(0)
    // The frosted buttons cannot be reached: they leave the page's tab order.
    await expect(restart).toHaveCount(0)
    await expect(controls.locator('[role="group"][inert]')).toHaveCount(1)

    await badge.click()
    await expect(badge).toHaveCount(0)
    await expect(padlock).toBeVisible()
    await expect(restart).toBeEnabled()
})

test('the player keeps its picture clear: sound, quality and full screen show under the mouse', async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('language', 'en'))
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto('/player?channel=1')
    const output = page.getByRole('region', { name: 'Live output', exact: true })
    const picture = output.locator('.aspect-video')
    const fullscreen = output.getByRole('button', { name: 'Full screen', exact: true })

    const choices = output.locator('.on-hover')
    await picture.hover()
    await expect(choices.first()).toHaveCSS('opacity', '1')
    await expect(fullscreen).toBeVisible()
    await expect(output.getByRole('slider', { name: 'Preview volume (only for you)', exact: true })).toBeVisible()
    // No badges or title on it: the Now card says what is on air.
    await expect(output.getByText('Playlist', { exact: true })).toHaveCount(0)
    // The channel's own volume stays in Settings; the Player has none.
    await expect(page.getByRole('region', { name: 'Playout controls', exact: true }).getByRole('slider')).toHaveCount(0)

    // Away from it, the choices step back.
    await page.mouse.move(5, 5)
    await expect(choices.first()).toHaveCSS('opacity', '0')
})

test('an operator without the Playlist page sees it frosted and locked on the Player', async ({ page, browser }) => {
    test.setTimeout(60_000)
    const headers = await adminHeaders(page)
    const username = 'e2e-player-only'
    const password = randomBytes(18).toString('hex')
    const created = await page.request.post('/api/user', {
        headers,
        data: {
            username,
            password,
            mail: 'player-only@example.invalid',
            role_id: 3,
            channel_ids: [1],
            two_factor: false,
            areas: ['player'],
        },
    })
    expect(created.ok(), `create: ${created.status()}`).toBeTruthy()
    const users = await (await page.request.get('/api/users', { headers })).json()
    const id = users.find((user: { username: string }) => user.username === username).id

    const context = await browser.newContext({
        baseURL: process.env.NOAR_E2E_BASE_URL,
        storageState: { cookies: [], origins: [] },
    })
    try {
        const operator = await context.newPage()
        await operator.addInitScript(() => localStorage.setItem('language', 'en'))
        await operator.goto('/login')
        await operator.locator('input[name="username"]').fill(username)
        await operator.locator('input[name="password"]').fill(password)
        await operator.getByRole('button', { name: 'Sign in', exact: true }).click()
        await expect(operator).not.toHaveURL(/\/login(?:\?|$)/)
        await operator.goto('/player?channel=1')

        const locked = operator.getByTestId('playlist-locked')
        await expect(locked).toBeVisible()
        await expect(locked.getByRole('heading', { name: 'The playlist is locked for you' })).toBeVisible()
        // Neither the playlist nor the library is there to use, and the menu has no Playlist.
        await expect(operator.getByRole('region', { name: 'Playlist', exact: true })).toBeHidden()
        await expect(operator.getByRole('complementary', { name: 'Library', exact: true })).toHaveCount(0)
        await expect(
            operator.getByRole('navigation', { name: 'Main', exact: true }).getByRole('link', { name: 'Playlist' }),
        ).toHaveCount(0)
        // The air and its controls are theirs.
        await expect(operator.getByRole('region', { name: 'Playout controls', exact: true })).toBeVisible()
    } finally {
        await context.close()
        await page.request.delete(`/api/user/${id}`, { headers })
    }
})
