import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import { useUpdates } from '../updates'

const auth = vi.hoisted(() => ({ role: 'global_admin' }))

vi.mock('@/composables/authFetch', () => ({ authFetch: vi.fn() }))
vi.mock('@/stores/auth', () => ({ useAuth: () => auth }))

function status(changes: Partial<UpdateStatus>): UpdateStatus {
    return {
        version: '3.10.0',
        commit: '6da76a23',
        commit_time: null,
        latest: null,
        available: false,
        checked_at: 1,
        error: null,
        auto_check: true,
        repository: 'LuizStSantos/NoAr',
        auto_update: false,
        update_time: '03:00',
        scheduled_at: null,
        updater: { configured: false, connected: false, address: null, error: null },
        ...changes,
    }
}

describe('the no-DNS warning', () => {
    beforeEach(() => {
        setActivePinia(createPinia())
        auth.role = 'global_admin'
    })

    it('shows when the last check failed for want of DNS', () => {
        const updates = useUpdates()

        updates.status = status({ error: 'GitHub did not answer: dns error', dns_missing: true })
        expect(updates.dnsMissing).toBe(true)
    })

    it('stays hidden for other failures and for servers that do not say', () => {
        const updates = useUpdates()

        updates.status = status({ error: 'GitHub answered 502 Bad Gateway', dns_missing: false })
        expect(updates.dnsMissing).toBe(false)

        updates.status = status({ error: 'GitHub did not answer: dns error' })
        expect(updates.dnsMissing).toBe(false)

        // A later check that succeeds clears it, whatever the flag says.
        updates.status = status({ error: null, dns_missing: true })
        expect(updates.dnsMissing).toBe(false)
    })

    it('is for global admins only', () => {
        auth.role = 'channel_admin'
        const updates = useUpdates()

        updates.status = status({ error: 'GitHub did not answer: dns error', dns_missing: true })
        expect(updates.dnsMissing).toBe(false)
    })
})
