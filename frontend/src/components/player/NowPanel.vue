<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import BreakStrip from '@/components/player/BreakStrip.vue'
import { useOnAir } from '@/composables/onAir'
import { useAudioMeter } from '@/composables/audioMeter'
import { clockShort, lengthLabel } from '@/composables/player'
import { type ProgramPart, partAt, partName as namePart, useProgramParts } from '@/composables/programParts'
import { fileStem, formatLength, splitDateTime } from '@/composables/schedule'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { usePlaylist } from '@/stores/playlist'
import { useSchedule } from '@/stores/schedule'

/** `fit`: the Player with its playlist: tighter, and it scrolls inside when it cannot fit its row. */
const props = withDefaults(defineProps<{ fit?: boolean }>(), { fit: false })

/** The tiles keep to one line in a fitted card; the full text shows on hover. */
const tileText = computed(() => (props.fit ? 'truncate' : 'line-clamp-2 break-words'))
const tileTime = computed(() => (props.fit ? 'truncate' : ''))

const { t, locale } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()
const playlistStore = usePlaylist()
const scheduleStore = useSchedule()
/** Ending or extending what the Scheduler put on air needs the Player or the Scheduler area. */
const canAct = computed(() => authStore.canUse('player') || authStore.canUse('schedule'))
const {
    channelNow,
    listNow,
    airsAt,
    clipLength,
    clipPosition,
    clipRemaining,
    currentTitle,
    nextGroup,
    onAirIndex,
    onAirItem,
} = useOnAir()

const stopping = ref(false)
const extending = ref(false)
/** The end typed for the live on air, `HH:MM`. */
const extendUntil = ref('')

/** The live on air's end as `HH:MM`, extensions included. */
const liveEnd = computed(() => active.value?.ends_at?.slice(11, 16) ?? '')

async function extend(change: { minutes: number } | { until: string }) {
    extending.value = true

    try {
        await scheduleStore.extendLive(change)
        await scheduleStore.loadStatus()
        extendUntil.value = ''
        indexStore.msgAlert('success', t('schedule.liveExtended', { end: liveEnd.value }), 3)
    } catch (err) {
        indexStore.msgAlert('error', err instanceof Error ? err.message : String(err), 5)
    } finally {
        extending.value = false
    }
}

const dateLabel = computed(() => {
    const label = channelNow.value.locale(locale.value.toLowerCase()).format('ddd, D MMM YYYY')

    return label.charAt(0).toUpperCase() + label.slice(1)
})

const progress = computed(() => (clipLength.value > 0 ? (clipPosition.value / clipLength.value) * 100 : 0))

/** An assembled program on air: its blocks and breaks on the bar, and the one airing. */
const { parts } = useProgramParts(computed(() => onAirItem.value?.source))
const partIndex = computed(() => partAt(parts.value, clipPosition.value))
const currentPart = computed(() => parts.value[partIndex.value])
const nextPart = computed(() => parts.value[partIndex.value + 1])
const partRemaining = computed(() =>
    currentPart.value ? Math.max(0, currentPart.value.start + currentPart.value.length - clipPosition.value) : 0,
)

function partName(part: ProgramPart): string {
    return namePart(t, parts.value, part)
}

function partFilled(part: ProgramPart): number {
    if (part.length <= 0) {
        return clipPosition.value >= part.start ? 100 : 0
    }

    return Math.min(100, Math.max(0, ((clipPosition.value - part.start) / part.length) * 100))
}

const PART_TRACK = { block: 'bg-base-300', break: 'bg-after-clip/25', live: 'bg-live/25' }
const PART_FILL = { block: 'bg-accent', break: 'bg-after-clip', live: 'bg-live' }
const PART_TEXT = { block: 'text-accent-text', break: 'text-after-clip', live: 'text-live' }

const nextIn = computed(() => (nextGroup.value ? Math.max(0, nextGroup.value.start - listNow.value) : 0))

const sync = computed(() => {
    const shift = playlistStore.shift ?? 0

    return {
        ok: Math.abs(shift) <= 2,
        value: `${shift >= 0 ? '+' : '−'}${Math.abs(shift).toLocaleString(locale.value, {
            minimumFractionDigits: 2,
            maximumFractionDigits: 2,
        })} s`,
    }
})

const active = computed(() => scheduleStore.status.active)
const activeProgress = computed(() =>
    active.value && active.value.planned_seconds > 0
        ? Math.min(100, (active.value.elapsed_seconds / active.value.planned_seconds) * 100)
        : 0,
)
const nextEvent = computed(() => [...scheduleStore.status.queued, ...scheduleStore.status.next][0])

function eventMode(occurrence: ScheduleOccurrence): string {
    if (occurrence.status === 'running') {
        return t('onair.eventWaiting')
    }

    if (occurrence.event.kind === 'live') {
        return t('onair.eventLive')
    }

    return occurrence.event.entry_mode === 'interrupt' ? t('onair.eventInterrupts') : t('onair.eventAfterClip')
}

const { loudnessLabel, meters } = useAudioMeter()

async function backToProgramme() {
    stopping.value = true

    try {
        await scheduleStore.stop()
        await scheduleStore.loadStatus()
    } catch (err) {
        indexStore.msgAlert('error', err instanceof Error ? err.message : String(err), 4)
    } finally {
        stopping.value = false
    }
}
</script>
<template>
    <section
        :aria-label="t('onair.now')"
        class="card-box"
        :class="fit ? 'px-4 py-3 overflow-y-auto overscroll-contain' : 'px-5 py-4.5'"
    >
        <!-- Fitted, the clock, the clip and the tiles share the card's height evenly. -->
        <div class="flex flex-col" :class="fit ? 'min-h-full justify-between gap-2.5' : 'gap-4.5'">
            <div class="flex flex-wrap items-end justify-between gap-x-3 gap-y-1">
                <div>
                    <div class="text-muted text-xs uppercase tracking-[0.08em]">{{ t('onair.now') }}</div>
                    <div
                        class="font-mono font-medium leading-[1.05] tabular"
                        :class="fit ? 'text-[clamp(30px,4.2vh,48px)]' : 'text-[40px] sm:text-[52px]'"
                    >
                        {{ channelNow.format('HH:mm:ss') }}
                    </div>
                </div>
                <div class="ms-auto text-right text-muted text-[13px]">
                    {{ dateLabel }}<br />{{ configStore.timezone }}
                </div>
            </div>

            <div
                v-if="active"
                class="rounded-[10px] border px-3.5 py-3 flex flex-col gap-2"
                :class="active.kind === 'live' ? 'border-live bg-live-soft' : 'border-accent bg-accent-soft'"
            >
                <div class="flex items-center justify-between gap-2">
                    <span class="font-semibold truncate">
                        {{
                            active.interrupted
                                ? t('schedule.interruptedFor', { title: active.title })
                                : t('schedule.onAirNow', { title: active.title })
                        }}
                    </span>
                    <span class="font-mono text-xs tabular">
                        {{ formatLength(active.elapsed_seconds) }} / {{ formatLength(active.planned_seconds) }}
                    </span>
                </div>
                <div class="h-1.5 rounded bg-base-300 overflow-hidden">
                    <div
                        class="h-full"
                        :class="active.kind === 'live' ? 'bg-live' : 'bg-accent'"
                        :style="{ width: `${activeProgress}%` }"
                    />
                </div>
                <div class="flex flex-wrap items-center justify-between gap-2 text-[13px]">
                    <span class="text-muted">
                        <template v-if="active.after_mode === 'continue' && active.interrupted">
                            {{
                                t('schedule.returnsTo', {
                                    title:
                                        active.interrupted.program ||
                                        active.interrupted.title ||
                                        fileStem(active.interrupted.source),
                                    position: formatLength(active.interrupted.position),
                                })
                            }}
                        </template>
                        <template v-else-if="active.after_mode === 'continue'">{{
                            t('schedule.returnsWhereStopped')
                        }}</template>
                        <template v-else>{{ t('schedule.returnsOnClock') }}</template>
                    </span>
                    <button v-if="canAct" class="btn-quiet min-h-9" :disabled="stopping" @click="backToProgramme">
                        {{ active.kind === 'live' ? t('schedule.endLiveNow') : t('schedule.backToProgramme') }}
                    </button>
                </div>
                <div
                    v-if="active.kind === 'live' && liveEnd"
                    class="flex flex-wrap items-center gap-2 text-[13px] border-t border-live/40 pt-2"
                    role="group"
                    :aria-label="t('schedule.extendLive')"
                >
                    <span class="text-muted">
                        {{ t('schedule.liveEndsAt', { end: liveEnd }) }}
                        <template v-if="active.extended_seconds">
                            · {{ t('schedule.liveExtendedBy', { length: formatLength(active.extended_seconds) }) }}
                        </template>
                    </span>
                    <span v-if="canAct" class="ms-auto flex flex-wrap items-center gap-1.5">
                        <button
                            v-for="minutes in [5, 15, 30]"
                            :key="minutes"
                            class="btn-quiet min-h-8 px-2.5"
                            :disabled="extending"
                            @click="extend({ minutes })"
                        >
                            +{{ minutes }} min
                        </button>
                        <form
                            class="flex items-center gap-1.5"
                            @submit.prevent="extendUntil && extend({ until: extendUntil })"
                        >
                            <input
                                v-model="extendUntil"
                                type="time"
                                class="field-input font-mono min-h-8 py-0 w-28"
                                :aria-label="t('schedule.extendUntil')"
                            />
                            <button
                                class="btn-quiet min-h-8 px-2.5"
                                type="submit"
                                :disabled="extending || !extendUntil"
                            >
                                {{ t('schedule.extendUntilButton') }}
                            </button>
                        </form>
                        <RouterLink
                            :to="{ name: 'settings-remote', hash: '#live-api' }"
                            class="link-accent text-[12px]"
                            >{{ t('schedule.liveRemote.link') }}</RouterLink
                        >
                    </span>
                </div>
            </div>

            <div class="flex flex-col gap-2">
                <div class="flex justify-between items-baseline gap-2">
                    <span class="font-semibold text-[17px] truncate" :title="currentTitle">
                        {{ playlistStore.playoutIsRunning ? currentTitle : t('onair.notRunning') }}
                    </span>
                    <span
                        class="font-mono font-medium text-accent-text tabular"
                        :class="fit ? 'text-[clamp(24px,3vh,32px)]' : 'text-[26px]'"
                    >
                        −{{ lengthLabel(clipRemaining) }}
                    </span>
                </div>
                <div
                    v-if="currentPart"
                    class="flex flex-wrap justify-between items-baseline gap-x-3 gap-y-0.5 text-[13px]"
                >
                    <span class="font-medium" :class="PART_TEXT[currentPart.kind]">
                        {{ partName(currentPart) }}
                        <span class="font-mono text-muted tabular">−{{ lengthLabel(partRemaining) }}</span>
                    </span>
                    <span v-if="nextPart" class="text-muted text-xs">
                        {{ t('onair.part.next', { part: partName(nextPart) }) }}
                    </span>
                </div>
                <!-- A program's blocks and breaks side by side, each as long as it airs. -->
                <div
                    v-if="parts.length"
                    class="h-2 flex gap-px rounded overflow-hidden"
                    role="img"
                    :aria-label="parts.map(partName).join(', ')"
                >
                    <div
                        v-for="(part, index) in parts"
                        :key="index"
                        class="h-full min-w-[3px] basis-0"
                        :class="PART_TRACK[part.kind]"
                        :style="{ flexGrow: Math.max(part.length, 1) }"
                        :title="`${partName(part)} · ${lengthLabel(part.length)}`"
                    >
                        <div
                            class="h-full transition-[width] duration-1000 ease-linear"
                            :class="PART_FILL[part.kind]"
                            :style="{ width: `${partFilled(part)}%` }"
                        />
                    </div>
                </div>
                <div v-else class="h-2 rounded bg-base-300 overflow-hidden">
                    <div
                        class="h-full bg-accent transition-[width] duration-1000 ease-linear"
                        :style="{ width: `${progress}%` }"
                    />
                </div>
                <div class="flex justify-between text-muted font-mono text-xs">
                    <span>{{
                        t('onair.positionOf', { position: lengthLabel(clipPosition), length: lengthLabel(clipLength) })
                    }}</span>
                    <span v-if="onAirIndex >= 0">
                        {{
                            t('onair.clipOf', {
                                index: (onAirIndex + 1).toLocaleString(locale),
                                total: playlistStore.playlist.length.toLocaleString(locale),
                            })
                        }}
                    </span>
                </div>
            </div>

            <BreakStrip />

            <div class="grid grid-cols-1 xs:grid-cols-3" :class="fit ? 'gap-2' : 'gap-2.5'">
                <div class="bg-raised rounded-[10px] px-3 min-w-0" :class="fit ? 'py-2' : 'py-2.5'">
                    <div class="text-muted text-xs">{{ t('onair.upNext') }}</div>
                    <template v-if="nextGroup">
                        <div class="font-semibold" :class="tileText" :title="nextGroup.title">
                            {{ nextGroup.title }}
                        </div>
                        <div class="font-mono text-xs text-muted" :class="tileTime">
                            {{ clockShort(airsAt(nextGroup.start)) }} ·
                            {{ t('onair.inTime', { time: lengthLabel(nextIn) }) }}
                        </div>
                    </template>
                    <div v-else class="text-muted">—</div>
                </div>
                <div class="bg-raised rounded-[10px] px-3 min-w-0" :class="fit ? 'py-2' : 'py-2.5'">
                    <div class="text-muted text-xs">{{ t('onair.sync') }}</div>
                    <template v-if="playlistStore.playoutIsRunning">
                        <div class="font-semibold" :class="sync.ok ? 'text-ok' : 'text-accent-text'">
                            {{ sync.ok ? t('onair.inSync') : t('onair.correcting') }}
                        </div>
                        <div class="font-mono text-xs text-muted" :class="tileTime">{{ sync.value }}</div>
                    </template>
                    <div v-else class="text-muted">—</div>
                </div>
                <div class="bg-raised rounded-[10px] px-3 min-w-0" :class="fit ? 'py-2' : 'py-2.5'">
                    <div class="text-muted text-xs">{{ t('onair.nextEvent') }}</div>
                    <template v-if="nextEvent">
                        <div class="font-semibold" :class="tileText" :title="nextEvent.event.title">
                            {{ nextEvent.event.title }}
                        </div>
                        <div class="font-mono text-xs text-muted" :class="tileTime">
                            {{ splitDateTime(nextEvent.start).time.slice(0, 5) }} · {{ eventMode(nextEvent) }}
                        </div>
                    </template>
                    <RouterLink v-else to="/schedule" class="link-accent text-[13px]">{{
                        t('onair.noEvent')
                    }}</RouterLink>
                </div>
            </div>

            <!-- Fitted, the player's picture shows the meter. -->
            <div v-if="!fit" class="flex flex-col gap-1.5">
                <div class="flex justify-between text-muted text-xs gap-2">
                    <span>{{ t('onair.audio') }}</span>
                    <span class="font-mono truncate">{{ loudnessLabel }}</span>
                </div>
                <div class="grid grid-cols-[34px_minmax(0,1fr)] gap-1.5 items-center font-mono text-[11px] text-muted">
                    <template v-for="meter in meters" :key="meter.label">
                        <span>{{ meter.label }}</span>
                        <div class="h-2 rounded bg-base-300 overflow-hidden flex">
                            <div class="bg-ok" :style="{ width: `${Math.min(meter.value, 85)}%` }" />
                            <div
                                class="bg-[#e0b43c]"
                                :style="{ width: `${Math.max(0, Math.min(meter.value, 95) - 85)}%` }"
                            />
                            <div class="bg-[#ff5a5f]" :style="{ width: `${Math.max(0, meter.value - 95)}%` }" />
                        </div>
                    </template>
                </div>
            </div>
        </div>
    </section>
</template>
