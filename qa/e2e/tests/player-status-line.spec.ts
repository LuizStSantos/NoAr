import { expect, test } from '@playwright/test'

test.use({ storageState: process.env.NOAR_E2E_STATE_PATH })

/** A playout on air for days, sending to SRT and to an extra NDI output. */
const onAir = {
    media: { source: '/media/clip.mp4', in: 0, out: 600, duration: 600, title: 'Clip' },
    index: 0,
    mode: 'playlist',
    elapsed: 30,
    shift: 0,
    uptime: 3 * 86400 + 4 * 3600,
    output_link: {
        state: 'connected',
        destination: 'srt://mediamtx.lan:8890',
        error: null,
        seconds: 100,
        connections: 1,
    },
    extra_outputs: [
        {
            id: 1,
            label: 'NDI',
            mode: 'ndi',
            state: 'connected',
            destination: 'NoAr Channel 1',
            error: null,
            seconds: 100,
            connections: 1,
        },
    ],
}

test.beforeEach(async ({ page }) => {
    await page.route('**/data/event/**', (route) =>
        route.fulfill({ contentType: 'text/event-stream', body: `data: ${JSON.stringify(onAir)}\n\n` }),
    )
    await page.setViewportSize({ width: 1366, height: 768 })
    await page.goto('/player')
    await expect(page.getByText('Output: sending to srt://mediamtx.lan:8890')).toBeAttached()
})

test('the XMLTV guide link stays in view under a Player on air with its outputs', async ({ page }) => {
    const link = page.getByRole('link', { name: 'XMLTV guide', exact: true })
    await expect(link).toBeInViewport({ ratio: 1 })
    await expect(link).toHaveAttribute('href', /^\/xmltv\/\d+\/guide\.xml$/)
})

test('the status cut off under the Player shows whole under the mouse', async ({ page }) => {
    const status = page.getByText('Output: sending to srt://mediamtx.lan:8890').locator('..')

    await status.hover()
    await expect(status).toHaveAttribute(
        'title',
        'On air for 3 d 04 h · Output: sending to srt://mediamtx.lan:8890 · NDI: sending to NoAr Channel 1',
    )
})
