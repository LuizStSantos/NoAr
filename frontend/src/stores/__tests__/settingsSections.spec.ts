import { describe, expect, it } from 'vitest'

import { countChannelChanges, SETTINGS_SECTIONS } from '../settings'

describe('settings pages', () => {
    it('each have a name of their own', () => {
        const names = SETTINGS_SECTIONS.map((section) => section.name)

        expect(new Set(names).size).toBe(names.length)
    })

    it('never edit the same setting on two pages', () => {
        const keys = SETTINGS_SECTIONS.flatMap((section) => section.keys.map((key) => [key, section.name] as const))

        for (const [key, page] of keys) {
            for (const [other, otherPage] of keys) {
                if (page !== otherPage) {
                    // `logging` on one page and `logging.detect_silence` on another would count one edit twice.
                    expect(key === other || other.startsWith(`${key}.`), `${key} on ${page} and ${otherPage}`).toBe(
                        false,
                    )
                }
            }
        }

        const fields = SETTINGS_SECTIONS.flatMap((section) => section.channelFields ?? [])
        expect(new Set(fields).size).toBe(fields.length)
    })

    it('edit every field of the channel somewhere', () => {
        const fields = new Set(SETTINGS_SECTIONS.flatMap((section) => section.channelFields ?? []))

        for (const field of ['name', 'timezone', 'preview_url', 'extra_extensions', 'storage', 'playlists', 'public']) {
            expect(fields.has(field as never), field).toBe(true)
        }
    })

    it('list the pages of a channel before those of the system', () => {
        const groups = SETTINGS_SECTIONS.map((section) => section.group)

        expect(groups.lastIndexOf('channel')).toBeLessThan(groups.indexOf('system'))
    })

    it('count the edits of a channel on one page only', () => {
        const saved = { name: 'TV', timezone: 'UTC', extra_extensions: 'jpg', storage: '/m' } as unknown as Channel
        const draft = { ...saved, name: 'TV 2', extra_extensions: 'jpg,png' } as Channel

        expect(countChannelChanges(draft, saved)).toBe(2)
        expect(countChannelChanges(draft, saved, ['name', 'timezone', 'preview_url'])).toBe(1)
        expect(countChannelChanges(draft, saved, ['storage', 'playlists', 'public'])).toBe(0)
    })
})
