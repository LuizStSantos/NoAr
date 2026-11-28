import { describe, expect, it } from 'vitest'

import { parseDeckLink, videoModeInfo, videoModeLabel } from '../videoModes'

describe('videoModeInfo', () => {
    it('renders interlaced modes at half their field rate', () => {
        expect(videoModeInfo('1080i5994')).toEqual({ width: 1920, height: 1080, fps: 29.97, interlaced: true })
        expect(videoModeInfo('1080i50')).toEqual({ width: 1920, height: 1080, fps: 25, interlaced: true })
    })

    it('renders progressive modes at their own rate', () => {
        expect(videoModeInfo('1080p2997')).toEqual({ width: 1920, height: 1080, fps: 29.97, interlaced: false })
        expect(videoModeInfo('720p50')).toEqual({ width: 1280, height: 720, fps: 50, interlaced: false })
        expect(videoModeInfo('2160p2398')).toMatchObject({ width: 3840, height: 2160, fps: 23.976 })
    })

    it('knows the standard definition modes', () => {
        expect(videoModeInfo('ntsc')).toEqual({ width: 720, height: 486, fps: 29.97, interlaced: true })
        expect(videoModeInfo('pal')).toEqual({ width: 720, height: 576, fps: 25, interlaced: true })
    })

    it('knows no other size or rate', () => {
        expect(videoModeInfo('1080p99')).toBeNull()
        expect(videoModeInfo('480p30')).toBeNull()
        expect(videoModeInfo('')).toBeNull()
    })
})

describe('videoModeLabel', () => {
    it('writes modes as engineers read them', () => {
        expect(videoModeLabel('1080i5994')).toBe('1080i 59.94')
        expect(videoModeLabel('1080i50')).toBe('1080i 50')
        expect(videoModeLabel('2160p2398')).toBe('2160p 23.98')
        expect(videoModeLabel('pal')).toBe('PAL')
        expect(videoModeLabel('custom')).toBe('custom')
    })
})

describe('parseDeckLink', () => {
    it('reads the card and the mode of a DeckLink address', () => {
        expect(parseDeckLink('decklink://2?mode=720p50')).toEqual({ device: '2', mode: '720p50' })
        expect(parseDeckLink(' DeckLink://1 ')).toEqual({ device: '1', mode: '1080i5994' })
        expect(parseDeckLink('srt://host:9000')).toEqual({ device: '0', mode: '1080i5994' })
    })
})
