import { describe, expect, it } from 'vitest'

import { airsAsEntry } from '@/composables/player'

describe('airsAsEntry', () => {
    it('takes a clip when the status names its file', () => {
        expect(
            airsAsEntry(
                { source: '/media/Series/Kitchen Stories S01E03.mp4' },
                '/media/Series/Kitchen Stories S01E03.mp4',
            ),
        ).toBe(true)
        expect(airsAsEntry({ source: '/media/Series/Kitchen Stories S01E03.mp4' }, '/media/Oceans.mp4')).toBe(false)
    })

    it('takes an assembled program while one of its blocks airs', () => {
        expect(
            airsAsEntry({ source: '/media/News/Morning News.program' }, '/media/News/Morning News/Block 1.mp4'),
        ).toBe(true)
        expect(
            airsAsEntry({ source: '/media/News/Morning News.PROGRAM' }, '/media/News/Morning News/Block 2.mp4'),
        ).toBe(true)
    })

    it('takes nothing without an item or while nothing airs', () => {
        expect(airsAsEntry(undefined, '/media/Oceans.mp4')).toBe(false)
        expect(airsAsEntry({ source: '/media/News/Morning News.program' }, undefined)).toBe(false)
        expect(airsAsEntry({ source: '/media/News/Morning News.program' }, '')).toBe(false)
    })
})
