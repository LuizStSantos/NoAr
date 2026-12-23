<script setup lang="ts">
import mpegts from 'mpegts.js'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import AudioMeterBars from '@/components/player/AudioMeterBars.vue'
import LiveVideo from '@/components/player/LiveVideo.vue'
import OutputStatus from '@/components/player/OutputStatus.vue'
import { useOnAir } from '@/composables/onAir'
import { storageLabel } from '@/composables/player'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { usePlaylist } from '@/stores/playlist'
import { useSchedule } from '@/stores/schedule'

/**
 * `compact`: a small monitor (Graphics › On air) keeps its picture clear; the details go under it.
 * `fit`: the Player with its playlist: a card as tall as the cards next to it, the picture
 * sized from that height with the audio meter on it, and the status line kept to one line.
 * The card next to it says what is on air, so the picture carries no badges or title; its
 * quality, sound and full screen show under the mouse.
 */
withDefaults(defineProps<{ compact?: boolean; fit?: boolean }>(), { compact: false, fit: false })
const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const playlistStore = usePlaylist()
const scheduleStore = useSchedule()
const { currentTitle } = useOnAir()

const muted = ref(true)

/** How loud the preview plays here, kept in this browser; 0 to 100. */
function savedVolume(): number {
    try {
        const value = Number(localStorage.getItem('noar.preview.volume') ?? 100)

        return Number.isFinite(value) ? Math.min(100, Math.max(0, value)) : 100
    } catch {
        return 100
    }
}

const listenVolume = ref(savedVolume())

function chooseVolume() {
    muted.value = listenVolume.value === 0

    try {
        localStorage.setItem('noar.preview.volume', String(listenVolume.value))
    } catch {
        // A private window keeps it only while open.
    }
}

const stage = ref<HTMLElement>()
const fullscreen = ref(false)

function toggleFullscreen() {
    if (document.fullscreenElement) {
        void document.exitFullscreen()
    } else {
        void stage.value?.requestFullscreen?.()
    }
}

function fullscreenChanged() {
    fullscreen.value = Boolean(stage.value) && document.fullscreenElement === stage.value
}

onMounted(() => document.addEventListener('fullscreenchange', fullscreenChanged))
onBeforeUnmount(() => document.removeEventListener('fullscreenchange', fullscreenChanged))

const channel = computed(() => configStore.channels[configStore.i])
/** Optional outside address (public HLS, CDN) set in the channel settings. */
const addressUrl = computed(() => channel.value?.preview_url?.trim() ?? '')
type PreviewQuality = 'light' | 'high'

/** Light by default: on a slow connection the full preview would stutter. */
function savedQuality(): PreviewQuality {
    try {
        return localStorage.getItem('noar.preview.quality') === 'high' ? 'high' : 'light'
    } catch {
        return 'light'
    }
}

const quality = ref<PreviewQuality>(savedQuality())

function chooseQuality(value: PreviewQuality) {
    quality.value = value

    try {
        localStorage.setItem('noar.preview.quality', value)
    } catch {
        // Only remembered for this visit.
    }
}

const directUrl = computed(() => {
    if (!channel.value) {
        return ''
    }

    const url = `/api/preview/${channel.value.id}`

    return quality.value === 'light' ? `${url}?quality=light` : url
})

type PreviewSource = 'direct' | 'address'

function savedSource(id: number | undefined): PreviewSource {
    try {
        return localStorage.getItem(`noar.preview.${id}`) === 'address' ? 'address' : 'direct'
    } catch {
        return 'direct'
    }
}

const source = ref<PreviewSource>(savedSource(channel.value?.id))
const useAddress = computed(() => source.value === 'address' && addressUrl.value !== '')
/** Browsers without live Media Source playback (older iPhones) cannot play the direct stream. */
const directSupported = mpegts.getFeatureList().mseLivePlayback
const direct = computed(() => !useAddress.value && directSupported && configStore.playout.output?.mode !== 'desktop')
/** NoAr's own HLS output, the fallback where the direct stream does not play. */
const hlsUrl = computed(() => {
    const output = configStore.playout.output

    if (!channel.value || output?.mode !== 'hls') {
        return ''
    }

    return `/public/${channel.value.id}/live/${output.hls_playlist_name?.trim() || 'stream'}.m3u8`
})
/** Live sources only have something to show while the playout runs. */
const previewUrl = computed(() => {
    if (useAddress.value) {
        return addressUrl.value
    }

    if (!playlistStore.playoutIsRunning) {
        return ''
    }

    if (direct.value) {
        return directUrl.value
    }

    return directSupported ? '' : addressUrl.value || hlsUrl.value
})
const placeholder = computed(() => {
    if (configStore.playout.output?.mode === 'desktop') {
        return t('onair.noPreview')
    }

    if (!playlistStore.playoutIsRunning) {
        return t('onair.previewWhenRunning')
    }

    return t('onair.previewUnsupported')
})

/** No picture yet after this long: say what the preview waits for. */
const WAIT_NOTICE_MS = 5000

const previewHasPicture = ref(false)
const previewWaiting = ref(false)
const previewError = ref('')
let waitTimer: ReturnType<typeof setTimeout> | undefined

const previewNotice = computed(() => {
    if (previewHasPicture.value) {
        return ''
    }

    if (previewError.value) {
        return t('onair.previewFailed', { reason: previewError.value })
    }

    if (previewWaiting.value) {
        return t('onair.previewWaiting')
    }

    return ''
})

function resetPreviewState() {
    clearTimeout(waitTimer)
    previewHasPicture.value = false
    previewWaiting.value = false
    previewError.value = ''
    waitTimer = setTimeout(() => (previewWaiting.value = true), WAIT_NOTICE_MS)
}

function previewPlaying() {
    clearTimeout(waitTimer)
    previewHasPicture.value = true
    previewError.value = ''
}

function previewFailed(reason: string) {
    previewHasPicture.value = false
    previewError.value = reason || t('onair.previewNoReason')
}

watch(() => `${source.value}:${previewUrl.value}`, resetPreviewState, { immediate: true })
onBeforeUnmount(() => clearTimeout(waitTimer))

function chooseSource(value: PreviewSource) {
    source.value = value

    try {
        localStorage.setItem(`noar.preview.${channel.value?.id}`, value)
    } catch {
        // Only remembered for this visit.
    }
}

watch(
    () => channel.value?.id,
    (id) => (source.value = savedSource(id)),
)

/** What feeds the output right now. */
const sourceLabel = computed(() => {
    const active = scheduleStore.status.active

    if (active) {
        return active.kind === 'live' ? t('onair.sourceScheduledLive') : t('onair.sourceScheduled')
    }

    return configStore.playout.processing?.mode === 'folder' ? t('onair.sourceFolder') : t('onair.sourcePlaylist')
})

/** `HLS · 1080p50 · 4,5 Mb/s` from the output settings. */
const outputLabel = computed(() => {
    const output = configStore.playout.output

    if (!output) {
        return ''
    }

    const kinds: Record<string, string> = { hls: 'HLS', ndi: 'NDI', sdi: 'SDI', desktop: 'Desktop' }
    const kind = output.mode === 'stream' ? output.stream_type.toUpperCase() : (kinds[output.mode] ?? output.mode)
    const fps = Number.isInteger(output.fps) ? output.fps : output.fps.toFixed(2)
    const parts = [kind, `${output.height}p${fps}`]
    const bitrate = output.video_options?.['b:v'] ?? output.video_options?.maxrate

    if (bitrate) {
        const match = /^(\d+(?:\.\d+)?)([kKmM]?)$/.exec(bitrate.trim())

        if (match) {
            // Encoder settings give plain numbers in kb/s.
            const value = Number(match[1]) * (match[2]?.toLowerCase() === 'm' ? 1 : 0.001)

            parts.push(`${value.toLocaleString(undefined, { maximumFractionDigits: 1 })} Mb/s`)
        }
    }

    return parts.join(' · ')
})

const clipLabel = computed(() => {
    const source = scheduleStore.status.active?.item || playlistStore.current.source || ''

    return storageLabel(source, channel.value?.storage ?? '')
})

const title = computed(() => {
    if (scheduleStore.status.active) {
        return scheduleStore.status.active.title
    }

    return playlistStore.playoutIsRunning ? currentTitle.value : t('onair.notRunning')
})
</script>
<template>
    <section :aria-label="t('onair.output')" class="flex flex-col" :class="fit ? 'card-box p-2.5 gap-2' : 'gap-2.5'">
        <div
            ref="stage"
            class="relative aspect-video bg-[#0b0c0d] rounded-box overflow-hidden border border-line"
            :class="{ 'preview-stage': fit }"
            @dblclick="fit && previewUrl && toggleFullscreen()"
        >
            <LiveVideo
                v-if="previewUrl"
                :key="`${source}:${previewUrl}`"
                :src="previewUrl"
                :direct="direct"
                :token="authStore.jwtToken"
                :muted="muted"
                :volume="listenVolume / 100"
                @playing="previewPlaying"
                @failed="previewFailed"
            />
            <div
                v-if="previewUrl && previewNotice"
                role="status"
                class="absolute inset-0 flex flex-col items-center justify-center gap-2 text-[#c9c7c3] text-sm p-6 text-center pointer-events-none"
            >
                <i class="bi bi-hourglass-split text-2xl" aria-hidden="true" />
                <span class="max-w-[46ch]">{{ previewNotice }}</span>
            </div>
            <div
                v-if="!previewUrl"
                class="absolute inset-0 flex flex-col items-center justify-center gap-2 text-[#8e8c88] text-sm p-6 text-center"
            >
                <i class="bi bi-camera-video-off text-2xl" aria-hidden="true" />
                {{ placeholder }}
            </div>

            <div v-if="!compact && !fit" class="absolute top-3.5 left-3.5 flex gap-2">
                <span
                    v-if="playlistStore.playoutIsRunning && playlistStore.failure"
                    class="bg-[#5a2a2d] text-white font-semibold text-xs tracking-wider px-2.5 py-1 rounded-md"
                >
                    <i class="bi bi-exclamation-triangle-fill" aria-hidden="true" /> {{ t('nav.offAir') }}
                </span>
                <span
                    v-else-if="playlistStore.playoutIsRunning"
                    class="bg-on-air text-white font-semibold text-xs tracking-wider px-2.5 py-1 rounded-md"
                >
                    ● {{ t('nav.onAir') }}
                </span>
                <span
                    v-else-if="playlistStore.statusKnown"
                    class="bg-[#3c3e44] text-[#e8e6e3] font-semibold text-xs tracking-wider px-2.5 py-1 rounded-md"
                >
                    {{ t('nav.stopped') }}
                </span>
                <span class="bg-[rgba(23,24,26,0.86)] text-[#e8e6e3] text-xs px-2.5 py-1 rounded-md">{{
                    sourceLabel
                }}</span>
            </div>
            <div
                v-if="!compact"
                class="absolute top-3.5 right-3.5 flex items-center gap-2"
                :class="{ 'on-hover': fit }"
            >
                <span
                    v-if="outputLabel && !fit"
                    class="bg-[rgba(23,24,26,0.86)] text-[#c9c7c3] font-mono text-xs px-2.5 py-1 rounded-md hidden sm:inline"
                >
                    {{ outputLabel }}
                </span>
                <div
                    v-if="direct && previewUrl"
                    role="radiogroup"
                    :aria-label="t('onair.previewQuality')"
                    class="flex bg-[rgba(23,24,26,0.86)] rounded-md p-0.5 text-xs"
                >
                    <button
                        v-for="option in ['light', 'high'] as const"
                        :key="option"
                        type="button"
                        role="radio"
                        :aria-checked="quality === option"
                        :title="option === 'light' ? t('onair.previewLightHint') : t('onair.previewHighHint')"
                        class="px-2 py-0.5 rounded cursor-pointer"
                        :class="quality === option ? 'bg-[#3c3e44] text-[#e8e6e3]' : 'text-[#a9a7a3]'"
                        @click="chooseQuality(option)"
                    >
                        {{ option === 'light' ? t('onair.previewLight') : t('onair.previewHigh') }}
                    </button>
                </div>
                <div
                    v-if="addressUrl"
                    role="radiogroup"
                    :aria-label="t('onair.previewSource')"
                    class="flex bg-[rgba(23,24,26,0.86)] rounded-md p-0.5 text-xs"
                >
                    <button
                        v-for="option in ['direct', 'address'] as const"
                        :key="option"
                        type="button"
                        role="radio"
                        :aria-checked="source === option"
                        :title="option === 'direct' ? t('onair.previewDirectHint') : addressUrl"
                        class="px-2 py-0.5 rounded cursor-pointer"
                        :class="source === option ? 'bg-[#3c3e44] text-[#e8e6e3]' : 'text-[#a9a7a3]'"
                        @click="chooseSource(option)"
                    >
                        {{ option === 'direct' ? t('onair.previewDirect') : t('onair.previewAddress') }}
                    </button>
                </div>
                <button
                    v-if="fit"
                    type="button"
                    class="w-7 h-7 rounded-md bg-[rgba(23,24,26,0.86)] text-[#e8e6e3] flex items-center justify-center cursor-pointer hover:bg-[#3c3e44] disabled:opacity-40"
                    :aria-label="fullscreen ? t('onair.exitFullscreen') : t('onair.fullscreen')"
                    :title="fullscreen ? t('onair.exitFullscreen') : t('onair.fullscreen')"
                    :disabled="!previewUrl"
                    @click="toggleFullscreen"
                >
                    <i
                        class="bi text-[13px]"
                        :class="fullscreen ? 'bi-fullscreen-exit' : 'bi-fullscreen'"
                        aria-hidden="true"
                    />
                </button>
            </div>

            <AudioMeterBars
                v-if="fit && playlistStore.playoutIsRunning"
                class="absolute right-2.5 bottom-2.5 h-[38%]"
            />

            <div
                v-if="fit"
                class="on-hover absolute left-2.5 bottom-2.5 ps-1 pe-3 py-1 flex items-center gap-2 rounded-full bg-black/70 text-[#e8e6e3]"
            >
                <button
                    type="button"
                    class="rounded-full w-8 h-8 flex-none flex items-center justify-center cursor-pointer hover:bg-white/10 disabled:opacity-40"
                    :aria-label="muted ? t('onair.listen') : t('onair.mute')"
                    :aria-pressed="!muted"
                    :disabled="!previewUrl"
                    @click="muted = !muted"
                >
                    <i class="bi" :class="muted ? 'bi-volume-mute' : 'bi-volume-up'" aria-hidden="true" />
                </button>
                <input
                    v-model.number="listenVolume"
                    type="range"
                    min="0"
                    max="100"
                    step="5"
                    class="range range-xs range-accent w-24"
                    :aria-label="t('onair.listenVolume')"
                    :title="t('onair.listenVolume')"
                    :disabled="!previewUrl"
                    @input="chooseVolume"
                />
            </div>

            <div
                v-if="!compact && !fit"
                class="absolute inset-x-0 bottom-0 bg-[rgba(11,12,13,0.82)] px-4 py-3 flex items-center gap-3.5 text-[#e8e6e3]"
            >
                <button
                    class="bg-[#2c2e33] rounded-full w-10 h-10 flex-none flex items-center justify-center cursor-pointer disabled:opacity-40"
                    :aria-label="muted ? t('onair.listen') : t('onair.mute')"
                    :aria-pressed="!muted"
                    :disabled="!previewUrl"
                    @click="muted = !muted"
                >
                    <i class="bi" :class="muted ? 'bi-volume-mute' : 'bi-volume-up'" aria-hidden="true" />
                </button>
                <div class="min-w-0">
                    <div class="font-semibold text-[15px] truncate">{{ title }}</div>
                    <div v-if="clipLabel" class="text-[#a9a7a3] text-[13px] truncate">{{ clipLabel }}</div>
                </div>
            </div>
        </div>

        <div v-if="compact" class="flex items-center gap-2 min-w-0 text-[13px]">
            <span
                v-if="playlistStore.playoutIsRunning && playlistStore.failure"
                class="bg-[#5a2a2d] text-white font-semibold text-[11px] tracking-wider px-2 py-0.5 rounded shrink-0"
                >{{ t('nav.offAir') }}</span
            >
            <span
                v-else-if="playlistStore.playoutIsRunning"
                class="bg-on-air text-white font-semibold text-[11px] tracking-wider px-2 py-0.5 rounded shrink-0"
                >● {{ t('nav.onAir') }}</span
            >
            <span
                v-else-if="playlistStore.statusKnown"
                class="bg-base-300 font-semibold text-[11px] tracking-wider px-2 py-0.5 rounded shrink-0"
                >{{ t('nav.stopped') }}</span
            >
            <span class="min-w-0 truncate" :title="clipLabel || title">
                <strong class="font-semibold">{{ title }}</strong>
                <span v-if="clipLabel" class="text-muted"> · {{ clipLabel }}</span>
            </span>
            <div
                v-if="direct && previewUrl"
                role="radiogroup"
                :aria-label="t('onair.previewQuality')"
                class="ms-auto flex bg-base-200 rounded-md p-0.5 text-xs shrink-0"
            >
                <button
                    v-for="option in ['light', 'high'] as const"
                    :key="option"
                    type="button"
                    role="radio"
                    :aria-checked="quality === option"
                    :title="option === 'light' ? t('onair.previewLightHint') : t('onair.previewHighHint')"
                    class="px-2 py-0.5 rounded cursor-pointer"
                    :class="quality === option ? 'bg-base-300' : 'text-muted'"
                    @click="chooseQuality(option)"
                >
                    {{ option === 'light' ? t('onair.previewLight') : t('onair.previewHigh') }}
                </button>
            </div>
            <button
                class="btn-icon min-h-8 min-w-8 shrink-0"
                :class="{ 'ms-auto': !(direct && previewUrl) }"
                :aria-label="muted ? t('onair.listen') : t('onair.mute')"
                :aria-pressed="!muted"
                :disabled="!previewUrl"
                @click="muted = !muted"
            >
                <i class="bi" :class="muted ? 'bi-volume-mute' : 'bi-volume-up'" aria-hidden="true" />
            </button>
        </div>

        <OutputStatus :one-line="fit" />
    </section>
</template>
<style scoped>
/* The fitted player shows its choices under the mouse, or when one has the focus; always on touch. */
.on-hover {
    opacity: 0;
    transition: opacity 150ms;
}

.preview-stage:hover .on-hover,
.on-hover:focus-within {
    opacity: 1;
}

@media (hover: none) {
    .on-hover {
        opacity: 1;
    }
}
</style>
