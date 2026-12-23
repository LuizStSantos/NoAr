import { expect, test, type Page } from '@playwright/test'

test.use({ storageState: process.env.NOAR_E2E_STATE_PATH })

const DNS_ERROR =
    'GitHub did not answer: error sending request for url (https://api.github.com/repos/LuizStSantos/NoAr/releases/latest): client error (Connect): dns error: failed to lookup address information: Temporary failure in name resolution'

/** The server's own update status, with the outcome of a failed check over it. */
async function failedCheck(page: Page, error: string, dnsMissing: boolean) {
    await page.route('**/api/system/update', async (route) => {
        const response = await route.fetch()
        const status = await response.json()

        await route.fulfill({
            response,
            json: { ...status, available: false, checked_at: Date.now(), error, dns_missing: dnsMissing },
        })
    })
}

test('a server without DNS says so on the home page and in Settings › Updates', async ({ page }) => {
    await failedCheck(page, DNS_ERROR, true)
    await page.goto('/')

    const notice = page.getByRole('alert').filter({ hasText: 'NoAr cannot look for new versions' })
    await expect(notice).toBeVisible()
    await notice.getByRole('link', { name: 'See how to fix it', exact: true }).click()

    await expect(page).toHaveURL(/\/configure\/updates/)
    const help = page.getByRole('alert').filter({ hasText: 'This server has no DNS server' })
    await expect(help).toContainText('/etc/resolv.conf')
    await expect(help).toContainText('docker restart noar')
    await expect(help).toContainText('docs/docker.md')
})

test('a check that fails for another reason gives no DNS warning', async ({ page }) => {
    await failedCheck(page, 'GitHub answered 502 Bad Gateway', false)
    await page.goto('/')
    await expect(page.getByRole('alert').filter({ hasText: 'NoAr cannot look for new versions' })).toHaveCount(0)

    await page.goto('/configure/updates')
    await expect(page.getByText('The last check failed: GitHub answered 502 Bad Gateway')).toBeVisible()
    await expect(page.getByText('This server has no DNS server')).toHaveCount(0)
})
