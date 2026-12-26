import { describe, expect, it, vi } from 'vitest'

import { groupClips } from '../programmes'

vi.mock('@/composables/authFetch', () => ({ authFetch: vi.fn() }))
vi.mock('@/i18n', () => ({ i18n: { t: (key: string) => key } }))

/** Playlist clips one after the other, `[name, seconds]` each. */
function playlist(...clips: Array<[string, number]>): PlaylistItem[] {
    let begin = 28800

    return clips.map(([name, seconds]) => {
        const item = { uid: name, begin, source: `/data/media/1/${name}.mp4`, duration: seconds, in: 0, out: seconds }

        begin += seconds

        return item
    })
}

/** What the guide lookup says of a clip, by how its name starts. */
function entryOf(_index: number, item: PlaylistItem): ClipProgramme {
    const name = item.uid
    const key = name.replace(/-\d+$/, '')

    return {
        key,
        title: key,
        sub_title: null,
        is_break: name.startsWith('ad'),
        insert: name.startsWith('ident'),
    }
}

function summary(items: PlaylistItem[]) {
    return groupClips(items, entryOf).map(({ id, title, first, last, start, end, inserts, breaks }) => ({
        id,
        title,
        first,
        last,
        start,
        end,
        inserts,
        breaks,
    }))
}

describe('grouping the playlist into programs', () => {
    it('puts the ident that opens the day in the program after it', () => {
        expect(summary(playlist(['ident-1', 57], ['show', 3599], ['ident-2', 34], ['film', 4200]))).toEqual([
            { id: 'ident-1', title: 'show', first: 0, last: 2, start: 28800, end: 32490, inserts: 2, breaks: 0 },
            { id: 'film', title: 'film', first: 3, last: 3, start: 32490, end: 36690, inserts: 0, breaks: 0 },
        ])
    })

    it('opens the first program with every break and ident before it', () => {
        expect(summary(playlist(['ad', 30], ['ident', 10], ['show', 600]))).toEqual([
            { id: 'ad', title: 'show', first: 0, last: 2, start: 28800, end: 29440, inserts: 1, breaks: 1 },
        ])
    })

    it('keeps idents with no program after them on their own', () => {
        expect(summary(playlist(['ident-1', 10], ['ad', 30], ['ident-2', 10]))).toEqual([
            { id: 'ident-1', title: 'ident', first: 0, last: 2, start: 28800, end: 28850, inserts: 1, breaks: 1 },
        ])
    })
})
