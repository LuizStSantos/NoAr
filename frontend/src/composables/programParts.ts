import { ref, watch, type Ref } from 'vue'

import { useConfig } from '@/stores/config'
import { useSchedule } from '@/stores/schedule'

/** A part of an assembled program (`.program`) as it airs. */
export interface ProgramPart {
    kind: 'block' | 'break' | 'live'
    /** Its number among the parts of its kind: block 2, break 1. */
    number: number
    /** Seconds from the start of the program. */
    start: number
    length: number
    /** The clip a block or live plays; the first commercial of a break. */
    source: string
    /** How many clips it plays: the commercials of a break. */
    clips: number
}

function clipLength(clip: { in: number; out: number }): number {
    return Math.max(0, clip.out - clip.in)
}

/** The parts of a program in order, with where each starts. */
export function programParts(program: AssembledProgram): ProgramPart[] {
    const counts = { block: 0, break: 0, live: 0 }
    let start = 0

    return program.segments.map((segment) => {
        const length =
            segment.kind === 'break'
                ? segment.clips.reduce((sum, clip) => sum + clipLength(clip), 0)
                : clipLength(segment)
        counts[segment.kind] += 1
        const part = {
            kind: segment.kind,
            number: counts[segment.kind],
            start,
            length,
            source: segment.kind === 'break' ? (segment.clips[0]?.source ?? '') : segment.source,
            clips: segment.kind === 'break' ? segment.clips.length : 1,
        }
        start += length

        return part
    })
}

/** The part on air `position` seconds into the program: the last part at its end; -1 with no parts. */
export function partAt(parts: ProgramPart[], position: number): number {
    if (!parts.length) {
        return -1
    }

    const index = parts.findIndex((part) => position < part.start + part.length)

    return index < 0 ? parts.length - 1 : index
}

/** The name of a part as the Player shows it: "Block 2 of 4". */
export function partName(
    t: (key: string, values: Record<string, unknown>) => string,
    parts: ProgramPart[],
    part: ProgramPart,
): string {
    const total = parts.filter((other) => other.kind === part.kind).length

    return t(`onair.part.${part.kind}`, { number: part.number, total })
}

/** How long programs read here are kept before they are read again. */
const KEEP_MS = 60_000
const cache = new Map<string, { at: number; parts: Promise<ProgramPart[]> }>()

/**
 * The parts of the program a playlist source names, or none for any other
 * clip. A program read in the last minute is not read again; after that an
 * edit shows the next time it is asked for.
 */
export function useProgramParts(source: Ref<string | undefined>): {
    parts: Ref<ProgramPart[]>
    loading: Ref<boolean>
} {
    const configStore = useConfig()
    const scheduleStore = useSchedule()
    const parts = ref<ProgramPart[]>([])
    const loading = ref(false)

    watch(
        source,
        async (path) => {
            if (!path || !/\.program$/i.test(path)) {
                parts.value = []
                loading.value = false

                return
            }

            const key = `${configStore.channels[configStore.i]?.id}:${path}`
            let entry = cache.get(key)

            if (!entry || Date.now() - entry.at > KEEP_MS) {
                entry = {
                    at: Date.now(),
                    parts: scheduleStore
                        .getProgram(path)
                        .then(programParts)
                        .catch(() => []),
                }
                cache.set(key, entry)
            }

            loading.value = true
            const read = await entry.parts

            if (source.value === path) {
                parts.value = read
                loading.value = false
            }
        },
        { immediate: true },
    )

    return { parts, loading }
}
