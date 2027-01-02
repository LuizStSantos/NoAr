<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import LiveFields from '@/components/live/LiveFields.vue'
import LiveTimes from '@/components/schedule/LiveTimes.vue'
import SheetEditor from '@/components/storage/SheetEditor.vue'
import { EVERY_DAY, MONDAY_TO_FRIDAY, SCHEDULE_COLORS } from '@/composables/schedule'
import { imageUrl, readSheet } from '@/composables/storage'
import { useDialogFocus } from '@/composables/dialogFocus'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useSchedule } from '@/stores/schedule'

/**
 * Schedule a live: a new one, made with the same fields as in Storage (name,
 * signal and usual length), or one that already exists in the storage.
 */
const props = defineProps<{ draft: LiveDraft | null }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const { t } = useI18n()
const configStore = useConfig()
const indexStore = useIndex()
const scheduleStore = useSchedule()

const date = ref('')
const start = ref('')
const end = ref('')
const repeatMode = ref<'once' | 'daily' | 'weekdays'>('once')
const repeatDays = ref(MONDAY_TO_FRIDAY)
const entryMode = ref<EntryMode>('interrupt')
const afterMode = ref<AfterMode>('clock')
const retrySeconds = ref(120)
const showInGuide = ref(true)
const signal = ref<SignalTest | null>(null)
const testing = ref(false)
const saving = ref(false)
const error = ref('')
/** A fresh form for every draft. */
const formKey = ref(0)
const form = ref<InstanceType<typeof LiveFields>>()

/** A saved live chosen in the dialog, when it was opened to make a new one. */
const chosen = ref<LiveSource | null>(null)
const existing = computed(() => props.draft?.live ?? chosen.value ?? undefined)
/** A new live can be swapped for a saved one; an event or a live handed in keeps its live. */
const canChoose = computed(() => !props.draft?.live && !props.draft?.event && scheduleStore.lives.length > 0)

function choose(path: string) {
    chosen.value = scheduleStore.lives.find((live) => live.path === path) ?? null
    signal.value = null
    error.value = ''
}

/** `HH:MM` plus `minutes`, wrapping past midnight. */
function addMinutes(time: string, minutes: number): string {
    const [hours, mins] = time.split(':').map(Number)
    const total = ((((hours ?? 0) * 60 + (mins ?? 0) + minutes) % 1440) + 1440) % 1440

    return `${String(Math.floor(total / 60)).padStart(2, '0')}:${String(total % 60).padStart(2, '0')}`
}

/** The live's usual length in minutes: of an existing live, or as typed in the form. */
const runtime = computed(() => existing.value?.runtime ?? form.value?.runtime ?? null)
/** The end follows the start and the usual length until it is changed by hand. */
const endFollows = ref(false)

function proposedEnd(): string | null {
    return runtime.value && start.value ? addMinutes(start.value.slice(0, 5), runtime.value) : null
}

function followEnd() {
    const proposed = proposedEnd()

    if (endFollows.value && proposed) {
        end.value = proposed
    }
}

watch([start, runtime], followEnd)
watch(end, (value) => {
    const proposed = proposedEnd()

    if (proposed && value.slice(0, 5) !== proposed) {
        endFollows.value = false
    }
})
const channelId = computed(() => configStore.channels[configStore.i]?.id ?? 0)
/** The folder of an existing live, whose sheet and poster the guide shows. */
const liveFolder = computed(() => existing.value?.path.split('/').slice(0, -1).join('/') ?? '')
const liveTitle = ref('')
const posterUrl = ref('')
const editingSheet = ref(false)

async function loadSheet() {
    liveTitle.value = existing.value?.title || existing.value?.name || ''
    posterUrl.value = ''

    if (!existing.value || !liveFolder.value || !channelId.value) {
        return
    }

    try {
        const sheet = await readSheet(channelId.value, liveFolder.value)

        liveTitle.value = sheet.fields.title || liveTitle.value
        posterUrl.value = sheet.poster ? await imageUrl(channelId.value, sheet.poster) : ''
    } catch {
        posterUrl.value = ''
    }
}

watch(existing, loadSheet, { immediate: true })

watch(
    () => props.draft,
    (draft) => {
        if (!draft) {
            return
        }

        const event = draft.event
        chosen.value = null
        date.value = draft.date
        start.value = draft.start
        end.value = draft.end
        repeatDays.value = event?.repeat_days || MONDAY_TO_FRIDAY
        repeatMode.value = !event?.repeat_days ? 'once' : event.repeat_days === EVERY_DAY ? 'daily' : 'weekdays'
        entryMode.value = event?.entry_mode ?? 'interrupt'
        afterMode.value = event?.after_mode ?? 'clock'
        retrySeconds.value = event?.retry_seconds ?? 120
        showInGuide.value = event?.show_in_guide ?? true
        signal.value = null
        error.value = ''
        editingSheet.value = false
        formKey.value++
        // A new event takes the live's usual length; a saved one keeps its end.
        endFollows.value = !event
        followEnd()
    },
    { immediate: true },
)

/** Test the signal of a live that already exists. */
async function testSignal() {
    const address = existing.value?.url.trim()

    if (!address) {
        error.value = t('schedule.needAddress')
        return
    }

    testing.value = true
    signal.value = null
    error.value = ''

    try {
        signal.value = await scheduleStore.testSignal(address)
    } catch (err) {
        error.value = err instanceof Error ? err.message : String(err)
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
        test.sample_rate ? `${test.sample_rate / 1000} kHz` : '',
    ]
        .filter(Boolean)
        .join(' · ')
})

async function save(schedule: boolean) {
    error.value = existing.value ? '' : (form.value?.check() ?? '')

    if (error.value) {
        return
    }

    if (schedule && (!date.value || !start.value || !end.value)) {
        error.value = t('schedule.needLiveTimes')
        return
    }

    if (schedule && repeatMode.value === 'weekdays' && !repeatDays.value) {
        error.value = t('schedule.needWeekday')
        return
    }

    saving.value = true

    try {
        const live = existing.value ?? (await form.value?.submit())

        if (!live) {
            return
        }

        if (schedule) {
            const withSeconds = (value: string) => (value.length === 5 ? `${value}:00` : value)
            const bits = repeatMode.value === 'once' ? 0 : repeatMode.value === 'daily' ? EVERY_DAY : repeatDays.value

            await scheduleStore.saveEvent(
                {
                    kind: 'live',
                    title: props.draft?.event?.title ?? '',
                    sources: [live.path],
                    start_date: date.value,
                    start_time: withSeconds(start.value),
                    end_time: withSeconds(end.value),
                    repeat_days: bits,
                    entry_mode: entryMode.value,
                    after_mode: afterMode.value,
                    show_in_guide: showInGuide.value,
                    retry_seconds: retrySeconds.value,
                    enabled: true,
                },
                props.draft?.event?.id,
            )
        }

        indexStore.msgAlert('success', schedule ? t('schedule.saved') : t('schedule.liveSaved'), 2)
        await scheduleStore.loadLives()
        emit('saved')
    } catch (err) {
        error.value = err instanceof Error ? err.message : String(err)
    } finally {
        saving.value = false
    }
}

const dialog = ref<HTMLElement>()

useDialogFocus(dialog, { open: () => props.draft !== null, onEscape: () => emit('close') })
</script>

<template>
    <div v-if="draft" class="z-50 fixed inset-0 bg-black/50 overflow-auto flex justify-center items-start py-8 px-3">
        <div
            ref="dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="live-dialog-title"
            tabindex="-1"
            class="outline-none w-full max-w-170 bg-base-100 border border-base-content/20 rounded-lg shadow-xl flex flex-col"
        >
            <div class="flex items-center justify-between px-5 py-3 border-b border-base-300">
                <h2 id="live-dialog-title" class="text-lg font-semibold flex items-center gap-2">
                    <i class="bi bi-broadcast" :style="{ color: SCHEDULE_COLORS.live }" />
                    {{ existing ? t('schedule.scheduleLive') : t('schedule.newLive') }}
                </h2>
                <button class="btn-icon" :aria-label="t('schedule.close')" @click="emit('close')">
                    <i class="bi bi-x-lg" />
                </button>
            </div>

            <div class="px-5 py-4 flex flex-col gap-5">
                <label v-if="canChoose" class="field-label">
                    {{ t('schedule.savedLive') }}
                    <select
                        class="field-input"
                        :value="chosen?.path ?? ''"
                        @change="choose(($event.target as HTMLSelectElement).value)"
                    >
                        <option value="">{{ t('schedule.createLive') }}</option>
                        <option v-for="live in scheduleStore.lives" :key="live.path" :value="live.path">
                            {{ live.title || live.name }} · {{ live.protocol }}
                        </option>
                    </select>
                </label>

                <template v-if="existing">
                    <div class="flex items-center gap-3 bg-base-200 rounded-md px-3 py-2">
                        <img v-if="posterUrl" :src="posterUrl" alt="" class="w-8 h-12 object-cover rounded flex-none" />
                        <i v-else class="bi bi-broadcast" :style="{ color: SCHEDULE_COLORS.live }" />
                        <div class="flex-1 min-w-0">
                            <div class="font-semibold truncate">{{ liveTitle }}</div>
                            <div class="font-mono text-xs text-muted truncate">{{ existing.url }}</div>
                        </div>
                        <span
                            class="text-xs border rounded-md px-1.5 leading-5"
                            :style="{ borderColor: SCHEDULE_COLORS.live }"
                        >
                            {{ existing.protocol }}
                        </span>
                        <button
                            class="btn-icon min-w-8 min-h-8"
                            :aria-label="t('storage.card.edit')"
                            :title="t('storage.card.edit')"
                            @click="editingSheet = true"
                        >
                            <i class="bi bi-card-text" />
                        </button>
                        <button class="btn-quiet" :disabled="testing" @click="testSignal">
                            <span v-if="testing" class="loading loading-spinner loading-xs" />
                            {{ t('schedule.testSignal') }}
                        </button>
                    </div>
                    <div
                        v-if="signalText"
                        class="text-sm flex items-center gap-2"
                        :class="signal?.ok ? 'text-ok' : 'text-error'"
                        role="status"
                    >
                        <i class="bi" :class="signal?.ok ? 'bi-check-lg' : 'bi-exclamation-triangle'" />
                        {{ signalText }}
                    </div>

                    <LiveTimes
                        v-model:date="date"
                        v-model:start="start"
                        v-model:end="end"
                        v-model:repeat-mode="repeatMode"
                        v-model:repeat-days="repeatDays"
                        v-model:entry-mode="entryMode"
                        v-model:after-mode="afterMode"
                        v-model:retry-seconds="retrySeconds"
                    />

                    <div class="border-t border-base-300 pt-4 flex flex-col gap-3">
                        <label class="flex items-center justify-between cursor-pointer">
                            <span class="font-semibold">{{ t('schedule.inGuide') }}</span>
                            <input v-model="showInGuide" type="checkbox" class="toggle toggle-accent" />
                        </label>
                        <p class="text-xs text-subtle">{{ t('schedule.guideFromFolder') }}</p>
                    </div>
                </template>

                <template v-else>
                    <LiveFields ref="form" :key="formKey" :channel-id="channelId" :live="null" :sheet="null">
                        <template #between>
                            <LiveTimes
                                v-model:date="date"
                                v-model:start="start"
                                v-model:end="end"
                                v-model:repeat-mode="repeatMode"
                                v-model:repeat-days="repeatDays"
                                v-model:entry-mode="entryMode"
                                v-model:after-mode="afterMode"
                                v-model:retry-seconds="retrySeconds"
                            />
                        </template>
                    </LiveFields>

                    <label class="border-t border-base-300 pt-4 flex items-center justify-between cursor-pointer">
                        <span class="font-semibold">{{ t('schedule.inGuide') }}</span>
                        <input v-model="showInGuide" type="checkbox" class="toggle toggle-accent" />
                    </label>
                </template>

                <p v-if="error" class="text-error text-sm" role="alert">{{ error }}</p>
            </div>

            <div class="flex justify-end gap-2 px-5 py-3 border-t border-base-300">
                <button class="btn-quiet" @click="emit('close')">{{ t('cancel') }}</button>
                <button v-if="!existing" class="btn-quiet" :disabled="saving" @click="save(false)">
                    {{ t('schedule.saveOnly') }}
                </button>
                <button class="btn-main" :disabled="saving" @click="save(true)">
                    <span v-if="saving" class="loading loading-spinner loading-sm" />
                    {{ existing ? t('schedule.schedule') : t('schedule.saveAndSchedule') }}
                </button>
            </div>
        </div>

        <SheetEditor
            v-if="editingSheet && liveFolder"
            :channel-id="channelId"
            :path="liveFolder"
            @close="editingSheet = false"
            @saved="loadSheet"
        />
    </div>
</template>
