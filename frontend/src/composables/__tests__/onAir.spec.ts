import { createPinia, setActivePinia } from 'pinia'
import { effectScope, type EffectScope } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { authFetch } from '@/composables/authFetch'
import { useOnAir } from '@/composables/onAir'
import { useConfig } from '@/stores/config'
import { usePlaylist } from '@/stores/playlist'

// 10:00:30 on the channel clock (UTC), before the module's clock is read.
vi.hoisted(() => {
    vi.useFakeTimers({ toFake: ['Date'] })
    vi.setSystemTime(new Date('2027-01-01T10:00:30Z'))
})

vi.mock('@/composables/authFetch', () => ({ authFetch: vi.fn(), AuthFetchError: class extends Error {} }))
vi.mock('@/i18n', () => ({ i18n: { t: (key: string) => key } }))

/** Clips one after the other from the day start, `[title, seconds]` each. */
function clips(...list: Array<[string, number]>): PlaylistItem[] {
    let begin = 0

    return list.map(([title, seconds]) => {
        const item = { uid: title, begin, title, source: `/media/${title}.mp4`, duration: seconds, in: 0, out: seconds }

        begin += seconds

        return item
    })
}

/** The day on air: News airs from 10:00 to 10:30, Cooking after it. */
const onAirDay = () => clips(['Night', 36000], ['News', 1800], ['Cooking', 1800])

let scope: EffectScope

function settle() {
    return new Promise((resolve) => setTimeout(resolve, 0))
}

beforeEach(() => {
    setActivePinia(createPinia())
    vi.spyOn(console, 'warn').mockImplementation(() => {})

    vi.mocked(authFetch).mockImplementation((async (url: string) => {
        if (url === '/api/playlist/1?date=2027-01-01') {
            return { channel: 'Channel 1', date: '2027-01-01', program: onAirDay() }
        }

        if (url.startsWith('/api/playlist/1?date=')) {
            return undefined
        }

        // No guide names: programs go by their titles.
        throw new Error('no names')
    }) as typeof authFetch)

    const configStore = useConfig()
    configStore.channels = [{ id: 1 } as Channel]
    configStore.i = 0
    configStore.timezone = 'UTC'
    configStore.playout = { playlist: { startInSec: 0, lengthInSec: 86400, infinit: false } } as PlayoutConfigExt

    const playlistStore = usePlaylist()
    playlistStore.playoutIsRunning = true
    playlistStore.currentIndex = 1
    playlistStore.current = { ...onAirDay()[1]!, title: undefined }
    playlistStore.elapsedSec = 30
    playlistStore.shift = 0

    scope = effectScope()
})

afterEach(() => {
    scope.stop()
    vi.mocked(authFetch).mockReset()
    vi.restoreAllMocks()
})

describe('what is on air while another day is on screen', () => {
    it('takes up next and the program on air from the day on air', async () => {
        const playlistStore = usePlaylist()
        // Another day with files: its 11:06 film must not show as up next.
        playlistStore.listDate = '2027-01-05'
        playlistStore.playlist = clips(['Film A', 40000], ['Film B', 7200])

        const onAir = scope.run(() => useOnAir())!

        // Until the day on air is read, nothing is shown rather than the day on screen.
        expect(onAir.nextGroup.value).toBeUndefined()

        await settle()
        await settle()

        expect(onAir.viewingOnAir.value).toBe(false)
        expect(onAir.onAirIndex.value).toBe(-1)
        expect(onAir.nextGroup.value?.title).toBe('Cooking')
        expect(onAir.nextGroup.value?.start).toBe(37800)
        expect(onAir.currentTitle.value).toBe('News')
        expect(onAir.onAirItem.value?.source).toBe('/media/News.mp4')
        expect(onAir.clipLength.value).toBe(1800)
        expect(vi.mocked(authFetch).mock.calls.map(([url]) => url)).not.toContain('/api/playlist/1?date=2027-01-05')
    })

    it('goes on to the next day after the last program of the day on air', async () => {
        const playlistStore = usePlaylist()
        playlistStore.listDate = '2026-12-30'
        playlistStore.playlist = clips(['Film A', 40000], ['Film B', 7200])
        playlistStore.currentIndex = 2
        playlistStore.current = { ...onAirDay()[2]!, title: undefined }

        const onAir = scope.run(() => useOnAir())!

        await settle()
        await settle()

        expect(onAir.currentTitle.value).toBe('Cooking')
        // Nothing after Cooking on the day on air, and the next day has no playlist.
        expect(onAir.nextGroup.value).toBeUndefined()
        expect(vi.mocked(authFetch).mock.calls.map(([url]) => url)).toContain('/api/playlist/1?date=2027-01-02')
    })

    it('keeps reading the list on screen when it is the day on air', async () => {
        const playlistStore = usePlaylist()
        playlistStore.listDate = '2027-01-01'
        playlistStore.playlist = onAirDay()

        const onAir = scope.run(() => useOnAir())!

        await settle()

        expect(onAir.viewingOnAir.value).toBe(true)
        expect(onAir.onAirIndex.value).toBe(1)
        expect(onAir.nextGroup.value?.title).toBe('Cooking')
        expect(onAir.currentTitle.value).toBe('News')
        expect(vi.mocked(authFetch).mock.calls.map(([url]) => url)).not.toContain('/api/playlist/1?date=2027-01-01')
    })
})
