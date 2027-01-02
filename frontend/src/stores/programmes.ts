import { computed, ref } from 'vue'
import { defineStore } from 'pinia'

import { authFetch } from '@/composables/authFetch'
import { playlistOperations } from '@/composables/helper'
import { fileName } from '@/composables/player'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { usePlaylist } from '@/stores/playlist'

/** Consecutive playlist clips that form one guide entry. */
export interface ProgrammeGroup {
    /** uid of the first clip, stable while clips are added inside the group. */
    id: string
    key: string
    title: string
    subTitle: string | null
    /** Index of the first and last clip in the playlist, inclusive. */
    first: number
    last: number
    /** Playlist seconds; may run past 86400 after midnight. */
    start: number
    end: number
    /** Short clips without a sheet (idents, promos) inside the program. */
    inserts: number
    /** Ads and filler inside the program. */
    breaks: number
}

function parentFolder(source: string): string {
    const parts = source.split('/').filter(Boolean)

    return parts.length > 1 ? (parts[parts.length - 2] ?? '') : ''
}

/** The guide entry of a clip whose name lookup is not in: its title or folder. */
function fallbackEntry(item: PlaylistItem): ClipProgramme {
    const folder = parentFolder(item.source)

    return {
        key: item.title || folder || item.source,
        title: item.title || folder || fileName(item.source),
        sub_title: null,
        is_break: Boolean(item.ad),
        insert: false,
    }
}

/** What tells two readings of a playlist apart for the name lookup. */
function clipSignature(item: PlaylistItem) {
    return [item.source, item.title ?? '', Boolean(item.ad), item.out - item.in]
}

/** What the name lookup sends for each clip. */
function clipQuery(item: PlaylistItem) {
    return {
        source: item.source,
        title: item.title || null,
        ad: Boolean(item.ad),
        length: Math.max(0, item.out - item.in),
    }
}

/**
 * Group consecutive clips into the programs the guide shows. Breaks and inserts
 * belong to the program they interrupt; those before the first program, such
 * as the ident that opens the day, open the program after them.
 */
export function groupClips(
    items: PlaylistItem[],
    entryAt: (index: number, item: PlaylistItem) => ClipProgramme,
): ProgrammeGroup[] {
    const list: ProgrammeGroup[] = []
    let lead: { index: number; item: PlaylistItem; entry: ClipProgramme }[] = []

    function extend(group: ProgrammeGroup, index: number, item: PlaylistItem, entry: ClipProgramme) {
        group.last = index
        group.end = (item.begin ?? 0) + (item.out - item.in)
        group.breaks += entry.is_break ? 1 : 0
        group.inserts += entry.insert && !entry.is_break ? 1 : 0
    }

    function open(index: number, item: PlaylistItem, entry: ClipProgramme): ProgrammeGroup {
        const group: ProgrammeGroup = {
            id: item.uid,
            key: entry.key,
            title: entry.title,
            subTitle: entry.sub_title,
            first: index,
            last: index,
            start: item.begin ?? 0,
            end: (item.begin ?? 0) + (item.out - item.in),
            inserts: 0,
            breaks: 0,
        }

        list.push(group)

        return group
    }

    items.forEach((item, index) => {
        const entry = entryAt(index, item)
        const last = list[list.length - 1]
        const joins = entry.is_break || entry.insert

        if (last && (joins || entry.key === last.key)) {
            extend(last, index, item, entry)
            return
        }

        if (!last && joins) {
            lead.push({ index, item, entry })
            return
        }

        const group = open(index, item, entry)
        const first = lead[0]

        if (first) {
            group.id = first.item.uid
            group.first = first.index
            group.start = first.item.begin ?? 0
            group.breaks += lead.filter(({ entry }) => entry.is_break).length
            group.inserts += lead.filter(({ entry }) => entry.insert && !entry.is_break).length
            lead = []
        }
    })

    // No program after them: the first one stands alone and the rest join it.
    for (const { index, item, entry } of lead) {
        const last = list[list.length - 1]

        if (last) {
            extend(last, index, item, entry)
        } else {
            open(index, item, entry)
        }
    }

    return list
}

/** A day's playlist read apart from the list on screen, and its programs. */
export interface DayProgrammes {
    items: PlaylistItem[]
    groups: ProgrammeGroup[]
}

/** Clips of the next day read to name its first program. */
const OPENING_CLIPS = 40
/** How long a day read apart is kept before it is read again: it can still be edited. */
const OPENING_MAX_AGE_MS = 60_000

/**
 * Program names of the playlist clips, from the same `.nfo` lookup the XMLTV
 * guide uses, so the player groups the list the way the guide will show it.
 */
export const useProgrammes = defineStore('programmes', () => {
    const playlistStore = usePlaylist()

    const entries = ref<ClipProgramme[]>([])
    const signature = ref('')
    /**
     * The first program of a day's playlist, by `channel:date`: what comes
     * next when the program on air is the last of its day. `null` when that
     * day has no playlist.
     */
    const opening = ref<{ key: string; group: ProgrammeGroup | null; at: number } | null>(null)
    let openingInFlight: string | null = null
    /**
     * The playlist on air, by `channel:date`, while the screen shows another
     * day: what is on air and what comes next are read from it.
     */
    const airDay = ref<{
        key: string
        items: PlaylistItem[]
        groups: ProgrammeGroup[]
        signature: string
        entries: ClipProgramme[]
        at: number
    } | null>(null)
    let airDayInFlight: string | null = null
    /** The lookup on its way, so callers that wait for it share one request. */
    let inFlight: { signature: string; done: Promise<void> } | null = null

    function currentSignature(): string {
        return JSON.stringify(playlistStore.playlist.map(clipSignature))
    }

    /** Look the names up for the playlist as it is now; resolves once they are in. */
    async function refresh() {
        const configStore = useConfig()
        const id = configStore.channels[configStore.i]?.id
        const wanted = currentSignature()

        if (!id || wanted === signature.value) {
            return
        }

        if (inFlight?.signature === wanted) {
            return inFlight.done
        }

        const done = lookup(id, wanted)

        inFlight = { signature: wanted, done }

        try {
            await done
        } finally {
            if (inFlight?.done === done) {
                inFlight = null
            }
        }
    }

    async function lookup(id: number, wanted: string) {
        const authStore = useAuth()
        const configStore = useConfig()
        const clips = playlistStore.playlist.map(clipQuery)

        if (!clips.length) {
            entries.value = []
            signature.value = wanted
            return
        }

        try {
            const result = await authFetch<ClipProgramme[]>(`/api/playlist/${id}/programs`, {
                method: 'POST',
                headers: { ...configStore.contentType, ...authStore.authHeader },
                body: JSON.stringify(clips),
            })

            if (currentSignature() === wanted) {
                entries.value = result
                signature.value = wanted
            }
        } catch {
            // Groups fall back to folder names until the lookup works.
        }
    }

    function entryAt(index: number, item: PlaylistItem): ClipProgramme {
        const entry = entries.value.length === playlistStore.playlist.length ? entries.value[index] : undefined

        return entry ?? fallbackEntry(item)
    }

    const groups = computed<ProgrammeGroup[]>(() => groupClips(playlistStore.playlist, entryAt))

    /** `date`'s playlist in its own copies, the first `limit` clips of it: the list on screen is not touched. */
    async function readPlaylist(id: number, date: string, limit?: number): Promise<PlaylistItem[]> {
        const authStore = useAuth()
        const data = await authFetch<Playlist | undefined>(`/api/playlist/${id}?date=${date}`, {
            method: 'GET',
            headers: authStore.authHeader,
        })

        if (!data?.program) {
            return []
        }

        const program = structuredClone(data.program)

        return playlistOperations().processPlaylist(date, limit ? program.slice(0, limit) : program, false)
    }

    /** The guide names of `items`; none while the lookup fails, so they go by title or folder. */
    async function nameClips(id: number, items: PlaylistItem[]): Promise<ClipProgramme[]> {
        const authStore = useAuth()
        const configStore = useConfig()

        if (!items.length) {
            return []
        }

        try {
            return await authFetch<ClipProgramme[]>(`/api/playlist/${id}/programs`, {
                method: 'POST',
                headers: { ...configStore.contentType, ...authStore.authHeader },
                body: JSON.stringify(items.map(clipQuery)),
            })
        } catch {
            return []
        }
    }

    function groupsOf(items: PlaylistItem[], found: ClipProgramme[]): ProgrammeGroup[] {
        return groupClips(
            items,
            (index, item) => (found.length === items.length ? found[index] : undefined) ?? fallbackEntry(item),
        )
    }

    /**
     * Read the first program of `date`'s playlist into `opening`, unless it
     * was read less than a minute ago. Its times are in that day's playlist
     * seconds.
     */
    async function loadOpening(date: string) {
        const configStore = useConfig()
        const id = configStore.channels[configStore.i]?.id
        const key = `${id}:${date}`

        if (
            !id ||
            openingInFlight === key ||
            (opening.value?.key === key && Date.now() - opening.value.at < OPENING_MAX_AGE_MS)
        ) {
            return
        }

        openingInFlight = key

        try {
            const program = await readPlaylist(id, date, OPENING_CLIPS)
            const found = await nameClips(id, program)

            opening.value = { key, group: groupsOf(program, found)[0] ?? null, at: Date.now() }
        } catch {
            // Nothing is shown as next until the playlist can be read.
        } finally {
            if (openingInFlight === key) {
                openingInFlight = null
            }
        }
    }

    /**
     * Read the playlist of `date`, the day on air, into `airDay` while the
     * screen shows another day, unless it was read less than a minute ago.
     * Names are looked up again only when its clips changed.
     */
    async function loadDay(date: string) {
        const configStore = useConfig()
        const id = configStore.channels[configStore.i]?.id
        const key = `${id}:${date}`

        if (
            !id ||
            airDayInFlight === key ||
            (airDay.value?.key === key && Date.now() - airDay.value.at < OPENING_MAX_AGE_MS)
        ) {
            return
        }

        airDayInFlight = key

        try {
            const items = await readPlaylist(id, date)
            const signature = JSON.stringify(items.map(clipSignature))
            const previous = airDay.value
            const kept =
                previous?.key === key && previous.signature === signature && previous.entries.length === items.length
                    ? previous.entries
                    : null
            const entries = kept ?? (await nameClips(id, items))

            airDay.value = { key, items, groups: groupsOf(items, entries), signature, entries, at: Date.now() }
        } catch {
            // What is on air is named from its status until the playlist can be read.
        } finally {
            if (airDayInFlight === key) {
                airDayInFlight = null
            }
        }
    }

    /** The day `loadDay` read for `date`, or null before it has. */
    function dayOf(date: string): DayProgrammes | null {
        const configStore = useConfig()
        const key = `${configStore.channels[configStore.i]?.id}:${date}`

        return airDay.value?.key === key ? { items: airDay.value.items, groups: airDay.value.groups } : null
    }

    /** The first program of `date`'s playlist, once `loadOpening` has read it. */
    function openingOf(date: string): ProgrammeGroup | null {
        const configStore = useConfig()
        const key = `${configStore.channels[configStore.i]?.id}:${date}`

        return opening.value?.key === key ? opening.value.group : null
    }

    function groupOf(index: number): ProgrammeGroup | undefined {
        return groups.value.find((group) => group.first <= index && index <= group.last)
    }

    /** How a clip sits in its program: an ad or filler, an insert, or a part of it. */
    function roleOf(index: number): 'break' | 'insert' | null {
        const item = playlistStore.playlist[index]

        if (!item) {
            return null
        }

        const entry = entryAt(index, item)

        if (entry.is_break) {
            return 'break'
        }

        return entry.insert ? 'insert' : null
    }

    /** Whether a clip comes from a commercials folder. */
    function isCommercial(index: number): boolean {
        return entries.value.length === playlistStore.playlist.length && Boolean(entries.value[index]?.commercial)
    }

    return { entries, groups, refresh, groupOf, roleOf, isCommercial, loadOpening, openingOf, loadDay, dayOf }
})
