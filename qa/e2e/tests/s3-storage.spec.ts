import { test, expect, type Page } from '@playwright/test'

test.skip(process.env.NOAR_E2E_WRITES !== '1', 'Requires runner-owned disposable staging.')
test.use({ storageState: process.env.NOAR_E2E_STATE_PATH })

async function headers(page: Page) {
    return { Authorization: `Bearer ${await page.evaluate(() => localStorage.getItem('token'))}` }
}

async function savedS3(page: Page) {
    const response = await page.request.get('/api/storage/s3/1', { headers: await headers(page) })
    expect(response.ok()).toBeTruthy()

    return await response.json()
}

test('S3 storage settings are saved without showing the secret, and a failing bucket is reported', async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('language', 'en'))
    await page.goto('/configure/s3?channel=1')
    await expect(page.getByRole('heading', { name: 'S3 storage', level: 1 })).toBeVisible()
    await expect(page.getByText('The sync is off. Turn it on, fill in the bucket and save.')).toBeVisible()
    await expect(page.getByRole('button', { name: 'Sync now' })).toBeDisabled()

    try {
        await page.getByRole('switch', { name: /Keep the storage in S3/ }).check()
        // Nothing listens there: the run fails, and the page says why.
        await page.getByLabel('Service address').fill('http://127.0.0.1:9')
        await page.getByLabel('Bucket name').fill('noar-e2e')
        await page.getByLabel('Folder in the bucket').fill('channel-1')
        await page.getByLabel('Access key').fill('e2e-key')
        await page.getByLabel('Secret key').fill('e2e-secret-value')

        await page.getByRole('button', { name: 'Test the connection' }).click()
        await expect(page.getByText(/The bucket cannot be listed/)).toBeVisible()

        const saved = page.waitForResponse(
            (response) => response.url().endsWith('/api/storage/s3/1') && response.request().method() === 'PUT',
        )
        await page.getByRole('button', { name: 'Save', exact: true }).click()
        const response = await saved
        expect(response.ok(), await response.text()).toBeTruthy()
        expect(await response.text()).not.toContain('e2e-secret-value')

        await page.reload()
        await expect(page.getByLabel('Secret key')).toHaveValue('')
        await expect(page.getByLabel('Secret key')).toHaveAttribute('placeholder', 'Saved, type to change it')
        await expect(page.getByLabel('Bucket name')).toHaveValue('noar-e2e')
        const stored = await savedS3(page)
        expect(stored.settings).toMatchObject({ enabled: true, has_secret: true, secret_access_key: '' })

        // Saving started the first run; it fails without stopping anything.
        await expect(page.getByRole('alert').filter({ hasText: /cannot be listed/ })).toBeVisible({ timeout: 30_000 })
        await expect(page.getByRole('button', { name: 'Sync now' })).toBeEnabled()
    } finally {
        // Leave the channel as it was for the other tests.
        const current = await savedS3(page)
        const response = await page.request.put('/api/storage/s3/1', {
            headers: await headers(page),
            data: { ...current.settings, enabled: false },
        })
        expect(response.ok(), await response.text()).toBeTruthy()
    }
})
