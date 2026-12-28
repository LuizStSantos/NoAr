<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import { LIVES_FOLDER, readSheet, saveSheet, storageJoin } from '@/composables/storage'
import { useConfig } from '@/stores/config'
import { useSchedule } from '@/stores/schedule'

/**
 * The fields of a live: its name, its signal and how long it usually lasts.
 * Storage and the Scheduler both use it. What the guide shows (title,
 * description, images, credits) is the live folder's sheet, edited in Storage
 * like the sheet of any program.
 *
 * The page that holds it asks `check()` before saving and `submit()` to save.
 */
const props = defineProps<{
    channelId: number
    /** The live to change; a new one is created in `Lives/` when missing. */
    live: LiveSource | null
    /** The live folder's sheet, to start from when changing it. */
    sheet: MediaSheet | null
}>()

const { t } = useI18n()
const configStore = useConfig()
const scheduleStore = useSchedule()

/** `SDI` is a video card on the server: Blackmagic DeckLink or a V4L2 capture card. */
type Protocol = 'SRT' | 'RTMP' | 'HLS' | 'UDP' | 'NDI' | 'SDI'

const PLACEHOLDERS: Record<Protocol, string> = {
    SRT: 'srt://203.0.113.10:9000?mode=caller&latency=200',
    RTMP: 'rtmp://203.0.113.10/live/stream-key',
    HLS: 'https://cdn.example.org/live/index.m3u8',
    UDP: 'udp://239.10.10.10:5000',
    NDI: 'ndi://STUDIO (Camera 1)',
    SDI: 'decklink://0?mode=auto&connection=sdi',
}

const fields = props.sheet?.fields

const name = ref(props.live?.name ?? '')
const protocol = ref<Protocol>(protocolOf(props.live?.protocol))
const url = ref(props.live?.url ?? '')
/** How long the live usually lasts, in minutes: the Scheduler proposes its end. */
const runtime = ref<number | null>(fields?.runtime ?? props.live?.runtime ?? null)
const signal = ref<SignalTest | null>(null)
const testing = ref(false)
const testError = ref('')

const editing = computed(() => Boolean(props.live))
const safeName = computed(() => name.value.trim().replace(/[\\/:*?"<>|]/g, ''))

function protocolOf(value?: string): Protocol {
    if (value === 'V4L2') {
        return 'SDI'
    }

    return value === 'RTMP' || value === 'HLS' || value === 'UDP' || value === 'NDI' || value === 'SDI' ? value : 'SRT'
}

/** Video card inputs on the server, to pick from instead of typing. */
const cardInputs = ref<VideoDevice[] | null>(null)
const searchingCards = ref(false)
const cardError = ref('')

async function findCards() {
    searchingCards.value = true
    cardError.value = ''

    try {
        const found = await configStore.getVideoDevices()

        cardInputs.value = found.devices.filter((device) => device.direction === 'input')
    } catch (err) {
        cardInputs.value = null
        cardError.value = err instanceof Error ? err.message : String(err)
    } finally {
        searchingCards.value = false
    }
}

/** A DeckLink input detects the incoming mode unless one is set. */
function pickCard(device: VideoDevice) {
    url.value = device.kind === 'decklink' ? `${device.address}?mode=auto&connection=auto` : device.address
}

/** NDI sources found on the network, to pick from instead of typing. */
const ndiSources = ref<string[] | null>(null)
const searchingNdi = ref(false)
const ndiError = ref('')

async function findNdiSources() {
    searchingNdi.value = true
    ndiError.value = ''

    try {
        ndiSources.value = await scheduleStore.ndiSources()
    } catch (err) {
        ndiSources.value = null
        ndiError.value = err instanceof Error ? err.message : String(err)
    } finally {
        searchingNdi.value = false
    }
}

// The tabs follow an address typed or pasted in full.
watch(url, (value) => {
    const scheme = value.trim().split('://')[0]?.toLowerCase()

    if (scheme === 'srt') {
        protocol.value = 'SRT'
    } else if (scheme === 'rtmp' || scheme === 'rtmps') {
        protocol.value = 'RTMP'
    } else if (scheme === 'http' || scheme === 'https') {
        protocol.value = 'HLS'
    } else if (scheme === 'udp') {
        protocol.value = 'UDP'
    } else if (scheme === 'ndi') {
        protocol.value = 'NDI'
    } else if (scheme === 'decklink' || scheme === 'v4l2') {
        protocol.value = 'SDI'
    }
})

function folderOf(path: string): string {
    return path.split('/').slice(0, -1).join('/')
}

async function testSignal() {
    const address = url.value.trim()

    testError.value = ''

    if (!address) {
        testError.value = t('schedule.needAddress')
        return
    }

    testing.value = true
    signal.value = null

    try {
        signal.value = await scheduleStore.testSignal(address)
    } catch (err) {
        testError.value = err instanceof Error ? err.message : String(err)
    } finally {
        testing.value = false
    }
}

const signalText = computed(() => {
    const test = signal.value

    if (!test) {
        return ''
    }

    if (!test.ok) {
        return t('schedule.signalFailed', { error: test.error ?? '' })
    }

    return [
        t('schedule.signalOk'),
        test.width && test.height ? `${test.width}×${test.height}` : '',
        test.fps ? `${test.fps} fps` : '',
        [test.video_codec, test.audio_codec].filter(Boolean).join(' / ').toUpperCase(),
    ]
        .filter(Boolean)
        .join(' · ')
})

/** What is missing before the live can be saved, or nothing. */
function check(): string {
    return safeName.value && url.value.trim() ? '' : t('schedule.needNameAndAddress')
}

/** Minutes typed, or nothing when the field is empty or not a positive number. */
function minutes(): number | null {
    return typeof runtime.value === 'number' && runtime.value > 0 ? Math.round(runtime.value) : null
}

/**
 * Save the live; returns it. A new live's sheet starts with its name as the
 * guide title. Its usual length goes into the sheet, and the rest of the sheet
 * is left as it is.
 */
async function submit(): Promise<LiveSource> {
    const address = url.value.trim()
    let live: LiveSource

    if (props.live) {
        live = address === props.live.url ? props.live : await scheduleStore.updateLive(props.live.path, address)
    } else {
        live = await scheduleStore.saveLive(safeName.value, address, { title: '', plot: '', genre: '', rating: '' })
    }

    const length = minutes()
    const before = props.live ? (fields?.runtime ?? props.live.runtime ?? null) : null

    if (length !== before) {
        const folder = folderOf(live.path)
        // The sheet as it is saved, so only the length changes.
        const current = props.sheet ?? (await readSheet(props.channelId, folder))

        await saveSheet(props.channelId, folder, {
            kind: current.kind,
            fields: { ...current.fields, title: current.fields.title || live.name, runtime: length },
        })
    }

    return live
}

defineExpose({ check, submit, runtime })
</script>

<template>
    <div v-if="editing" class="flex flex-col gap-1">
        <span class="text-xs text-muted">{{ t('schedule.name') }}</span>
        <span class="font-semibold">{{ live?.name }}</span>
        <span class="text-xs text-subtle">{{ t('storage.live.renameHint') }}</span>
    </div>
    <label v-else class="field-label">
        {{ t('schedule.name') }}
        <input v-model="name" class="field-input" :placeholder="t('schedule.liveNamePlaceholder')" />
    </label>

    <div class="flex flex-col gap-2">
        <div class="text-xs text-muted">{{ t('schedule.signal') }}</div>
        <div class="flex w-fit" role="group" :aria-label="t('schedule.protocol')">
            <button
                v-for="option in ['SRT', 'RTMP', 'HLS', 'UDP', 'NDI', 'SDI'] as Protocol[]"
                :key="option"
                type="button"
                class="border min-h-9 px-4 cursor-pointer first:rounded-s-field last:rounded-e-field -ms-px first:ms-0"
                :class="
                    protocol === option
                        ? 'bg-live border-live text-[#1c1c1c] font-semibold'
                        : 'bg-transparent border-line-strong text-base-content'
                "
                :aria-pressed="protocol === option"
                @click="protocol = option"
            >
                {{ option === 'SDI' ? t('schedule.cardTab') : option }}
            </button>
        </div>
        <div class="flex gap-2">
            <input
                v-model="url"
                class="field-input flex-1 min-w-0 font-mono"
                :aria-label="t('schedule.address')"
                :placeholder="PLACEHOLDERS[protocol]"
            />
            <button
                v-if="protocol === 'NDI'"
                type="button"
                class="btn-quiet"
                :disabled="searchingNdi"
                @click="findNdiSources"
            >
                <span v-if="searchingNdi" class="loading loading-spinner loading-xs" />
                {{ t('schedule.findNdi') }}
            </button>
            <button
                v-if="protocol === 'SDI'"
                type="button"
                class="btn-quiet"
                :disabled="searchingCards"
                @click="findCards"
            >
                <span v-if="searchingCards" class="loading loading-spinner loading-xs" />
                {{ t('schedule.findCards') }}
            </button>
            <button type="button" class="btn-quiet" :disabled="testing" @click="testSignal">
                <span v-if="testing" class="loading loading-spinner loading-xs" />
                {{ t('schedule.testSignal') }}
            </button>
        </div>
        <div v-if="protocol === 'SDI' && (cardInputs || cardError)" class="flex flex-wrap gap-2" role="status">
            <span v-if="cardError" class="text-sm text-error">{{ cardError }}</span>
            <span v-else-if="!cardInputs?.length" class="text-sm text-muted">{{ t('schedule.noCards') }}</span>
            <button
                v-for="device in cardInputs ?? []"
                :key="device.address"
                type="button"
                class="btn-quiet min-h-8 text-[13px]"
                :aria-pressed="url.startsWith(device.address)"
                @click="pickCard(device)"
            >
                {{ device.name }} <span class="font-mono text-muted">{{ device.address }}</span>
            </button>
        </div>
        <div v-if="protocol === 'NDI' && (ndiSources || ndiError)" class="flex flex-wrap gap-2" role="status">
            <span v-if="ndiError" class="text-sm text-error">{{ ndiError }}</span>
            <span v-else-if="!ndiSources?.length" class="text-sm text-muted">{{ t('schedule.noNdiSources') }}</span>
            <button
                v-for="source in ndiSources ?? []"
                :key="source"
                type="button"
                class="btn-quiet min-h-8 font-mono text-[13px]"
                :aria-pressed="url === `ndi://${source}`"
                @click="url = `ndi://${source}`"
            >
                {{ source }}
            </button>
        </div>
        <div
            v-if="signalText || testError"
            class="text-sm flex items-center gap-2"
            :class="signal?.ok ? 'text-ok' : 'text-error'"
            role="status"
        >
            <i class="bi" :class="signal?.ok ? 'bi-check-lg' : 'bi-exclamation-triangle'" aria-hidden="true" />
            {{ testError || signalText }}
        </div>
    </div>

    <div class="flex flex-col gap-1.5">
        <label class="field-label max-w-60">
            {{ t('storage.live.runtime') }}
            <span class="flex items-center gap-2 min-w-0">
                <input
                    v-model.number="runtime"
                    type="number"
                    min="1"
                    max="1440"
                    step="1"
                    class="field-input font-mono min-w-0 flex-1"
                    :placeholder="t('storage.live.runtimePlaceholder')"
                    aria-describedby="live-runtime-hint"
                />
                <span class="text-[13px] text-muted shrink-0">min</span>
            </span>
        </label>
        <span id="live-runtime-hint" class="field-hint">{{ t('storage.live.runtimeHint') }}</span>
    </div>

    <slot name="between" />

    <p class="m-0 text-[13px] text-muted">
        {{ editing ? t('storage.live.sheetElsewhere') : t('storage.live.sheetLater') }}
    </p>

    <div v-if="!editing && safeName" class="bg-base-200 rounded-md px-3 py-2.5 flex flex-col gap-1">
        <div class="text-xs text-subtle">{{ t('storage.live.savedAs') }}</div>
        <pre
            class="m-0 font-mono text-xs leading-relaxed whitespace-pre-wrap">{{ storageJoin(LIVES_FOLDER, safeName) }}/
   signal.live   <span class="text-base-content/50">← {{ t('schedule.fileAddress') }}</span>
   tvshow.nfo    <span class="text-base-content/50">← {{ t('storage.live.fileGuide') }}</span></pre>
    </div>
</template>
