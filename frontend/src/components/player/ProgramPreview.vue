<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import { createFilePreviewUrl } from '@/composables/fileAccess'
import { fileName, lengthLabel } from '@/composables/player'
import { type ProgramPart, partAt, partName, programParts } from '@/composables/programParts'
import { useSchedule } from '@/stores/schedule'

/**
 * Watch an assembled program (`.program`) before it airs: its clips one
 * after the other, each for the part it airs, with its blocks and breaks
 * on the bar to jump between them.
 */
const props = defineProps<{ channelId: number | undefined; source: string }>()

const { t } = useI18n()
const scheduleStore = useSchedule()

interface PreviewClip {
    source: string
    in: number
    out: number
    /** Seconds from the start of the program. */
    start: number
    /** Its part in `parts`. */
    part: number
    live: boolean
}

const title = ref('')
const parts = ref<ProgramPart[]>([])
const clips = ref<PreviewClip[]>([])
const failed = ref('')
const loading = ref(true)
/** The clip on screen, and how far into its part it is. */
const index = ref(0)
const offset = ref(0)
const url = ref('')
const video = ref<HTMLVideoElement>()
/** Where the clip being loaded starts playing, from its in point. */
let pendingSeek = 0
/** Bumped by each load, so a slow access ticket does not replace a newer clip. */
let loads = 0
/** A clip is loading: the one before keeps sending time updates until it is replaced. */
let switching = false

const clip = computed(() => clips.value[index.value])
const position = computed(() => (clip.value?.start ?? 0) + offset.value)
const total = computed(() => parts.value.reduce((sum, part) => sum + part.length, 0))
const partIndex = computed(() => partAt(parts.value, position.value))

const PART_TRACK = { block: 'bg-base-300', break: 'bg-after-clip/25', live: 'bg-live/25' }
const PART_FILL = { block: 'bg-accent', break: 'bg-after-clip', live: 'bg-live' }
const PART_TEXT = { block: 'text-accent-text', break: 'text-after-clip', live: 'text-live' }

function nameOf(part: ProgramPart): string {
    return partName(t, parts.value, part)
}

function filled(part: ProgramPart): number {
    if (part.length <= 0) {
        return position.value >= part.start ? 100 : 0
    }

    return Math.min(100, Math.max(0, ((position.value - part.start) / part.length) * 100))
}

onMounted(async () => {
    try {
        const program = await scheduleStore.getProgram(props.source)
        let start = 0

        title.value = program.title
        parts.value = programParts(program)
        clips.value = program.segments.flatMap((segment, part) =>
            (segment.kind === 'break' ? segment.clips : [segment]).map((item) => {
                const entry = {
                    source: item.source,
                    in: item.in,
                    out: item.out,
                    start,
                    part,
                    live: segment.kind === 'live',
                }
                start += Math.max(0, item.out - item.in)

                return entry
            }),
        )
        await load(0, 0)
    } catch (error) {
        failed.value = error instanceof Error ? error.message : String(error)
    } finally {
        loading.value = false
    }
})

async function load(target: number, at: number) {
    const item = clips.value[target]

    if (!item) {
        return
    }

    const mine = ++loads
    index.value = target
    offset.value = at
    switching = true

    if (item.live) {
        url.value = ''
        switching = false

        return
    }

    try {
        const src = await createFilePreviewUrl(props.channelId, `/${item.source.replace(/^\/+/, '')}`)

        if (mine === loads) {
            pendingSeek = at
            url.value = src
        }
    } catch (error) {
        switching = false
        failed.value = error instanceof Error ? error.message : String(error)
    }
}

function loaded() {
    const player = video.value

    if (!player || !clip.value) {
        return
    }

    player.currentTime = clip.value.in + pendingSeek
    pendingSeek = 0
    switching = false
    player.play().catch(() => {})
}

function timeUpdate() {
    const player = video.value
    const item = clip.value

    if (!player || !item || switching) {
        return
    }

    offset.value = Math.max(0, player.currentTime - item.in)

    if (player.currentTime >= item.out - 0.05) {
        next()
    }
}

function next() {
    if (switching) {
        return
    }

    if (index.value + 1 < clips.value.length) {
        load(index.value + 1, 0)
    } else {
        video.value?.pause()
    }
}

/** Play from `seconds` into the program. */
function seek(seconds: number) {
    let target = 0

    clips.value.forEach((item, position) => {
        if (item.start <= seconds) {
            target = position
        }
    })

    const item = clips.value[target]

    if (!item) {
        return
    }

    const at = Math.max(0, Math.min(seconds - item.start, item.out - item.in))

    if (target === index.value && url.value && video.value) {
        video.value.currentTime = item.in + at
        offset.value = at
    } else {
        load(target, at)
    }
}

function seekInPart(event: MouseEvent, part: ProgramPart) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect()
    const share = box.width > 0 ? (event.clientX - box.left) / box.width : 0

    seek(part.start + Math.max(0, Math.min(1, share)) * part.length)
}
</script>

<template>
    <div class="w-5xl max-w-full flex flex-col gap-3">
        <p v-if="failed" class="m-0 text-error">{{ failed }}</p>
        <p v-else-if="loading" class="m-0 text-muted">{{ t('onair.part.loading') }}</p>

        <template v-else>
            <div class="aspect-video bg-black rounded-field overflow-hidden flex items-center justify-center">
                <video
                    v-if="url"
                    ref="video"
                    :src="url"
                    controls
                    preload="auto"
                    playsinline
                    class="w-full h-full object-contain"
                    @loadedmetadata="loaded"
                    @timeupdate="timeUpdate"
                    @ended="next"
                />
                <div v-else-if="clip?.live" class="flex flex-col items-center gap-3 text-white text-center px-6">
                    <i class="bi bi-broadcast text-3xl text-live" aria-hidden="true" />
                    <span>{{ t('onair.part.livePreview', { name: fileName(clip.source) }) }}</span>
                    <button type="button" class="btn-quiet" @click="next">{{ t('onair.part.skip') }}</button>
                </div>
            </div>

            <div class="flex flex-wrap justify-between items-baseline gap-x-3 text-[13px]">
                <span v-if="parts[partIndex]" class="font-medium" :class="PART_TEXT[parts[partIndex]!.kind]">
                    {{ nameOf(parts[partIndex]!) }}
                    <span class="text-muted font-normal">· {{ fileName(clip?.source ?? '') }}</span>
                </span>
                <span class="font-mono tabular text-muted">{{ lengthLabel(position) }} / {{ lengthLabel(total) }}</span>
            </div>

            <!-- The program's parts, each as long as it airs: click to watch from there. -->
            <div class="h-3 flex gap-px rounded overflow-hidden">
                <button
                    v-for="(part, number) in parts"
                    :key="number"
                    type="button"
                    class="h-full min-w-[4px] basis-0 p-0 border-0 cursor-pointer"
                    :class="PART_TRACK[part.kind]"
                    :style="{ flexGrow: Math.max(part.length, 1) }"
                    :aria-label="t('onair.part.watchFrom', { part: nameOf(part) })"
                    :title="`${nameOf(part)} · ${lengthLabel(part.length)}`"
                    @click="seekInPart($event, part)"
                >
                    <span class="block h-full" :class="PART_FILL[part.kind]" :style="{ width: `${filled(part)}%` }" />
                </button>
            </div>

            <ol class="m-0 p-0 list-none flex flex-col text-xs" :aria-label="t('onair.part.list')">
                <li v-for="(part, number) in parts" :key="number">
                    <button
                        type="button"
                        class="w-full flex items-baseline gap-2.5 min-w-0 px-2 py-1 rounded bg-transparent border-0 text-left text-inherit cursor-pointer hover:bg-raised"
                        :class="number === partIndex ? 'bg-raised' : ''"
                        :aria-current="number === partIndex ? 'true' : undefined"
                        @click="seek(part.start)"
                    >
                        <span class="font-mono tabular text-muted flex-none whitespace-nowrap">{{
                            lengthLabel(part.start)
                        }}</span>
                        <span
                            class="flex-none"
                            :class="number === partIndex ? `font-semibold ${PART_TEXT[part.kind]}` : ''"
                            >{{ nameOf(part) }}</span
                        >
                        <span class="truncate text-muted" :title="part.source">{{
                            part.kind === 'break'
                                ? t('onair.part.commercials', { count: part.clips }, part.clips)
                                : fileName(part.source)
                        }}</span>
                        <span class="font-mono tabular text-muted flex-none ms-auto">{{
                            lengthLabel(part.length)
                        }}</span>
                    </button>
                </li>
            </ol>
        </template>
    </div>
</template>
