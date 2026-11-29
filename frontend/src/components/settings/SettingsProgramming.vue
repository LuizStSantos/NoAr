<script setup lang="ts">
import dayjs from 'dayjs'

import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import RadioCards from '@/components/settings/RadioCards.vue'
import SaveBar from '@/components/settings/SaveBar.vue'
import SectionCard from '@/components/settings/SectionCard.vue'
import ToggleRow from '@/components/settings/ToggleRow.vue'
import UnitInput from '@/components/settings/UnitInput.vue'
import StoragePicker from '@/components/schedule/StoragePicker.vue'
import GenericModal from '@/components/utils/GenericModal.vue'
import { usePlayoutPage } from '@/composables/settingsPage'

const { t, locale } = useI18n()
const { ready, changes, alsoSaves, restarts, saveLabel, save, discard, settings, configStore } =
    usePlayoutPage('programming')

const TIME = /^([01]?\d|2[0-4]):[0-5]\d:[0-5]\d$/

const picking = ref(false)

const modes = computed(() => [
    {
        value: 'playlist',
        label: t('settings.programming.modePlaylist'),
        description: t('settings.programming.modePlaylistHint'),
    },
    {
        value: 'folder',
        label: t('settings.programming.modeFolder'),
        description: t('settings.programming.modeFolderHint'),
    },
])

const dayStartValid = computed(() => TIME.test(configStore.playout.playlist.day_start))
const lengthValid = computed(() => TIME.test(configStore.playout.playlist.length))

function seconds(time: string): number {
    const [h = 0, m = 0, s = 0] = time.split(':').map(Number)

    return h * 3600 + m * 60 + s
}

/** "The playlist of 14 Oct runs from 14 Oct 06:00 to 15 Oct 06:00." */
const dayExample = computed(() => {
    if (!dayStartValid.value || !lengthValid.value) {
        return ''
    }

    const start = dayjs()
        .startOf('day')
        .add(seconds(configStore.playout.playlist.day_start), 'second')
        .locale(locale.value.toLowerCase())
    const end = start.add(seconds(configStore.playout.playlist.length), 'second')

    return t('settings.programming.dayExample', {
        day: start.format('D MMM'),
        start: start.format('D MMM HH:mm'),
        end: end.format('D MMM HH:mm'),
    })
})

function pickFiller(file: { path: string }) {
    configStore.playout.storage.filler = file.path
    picking.value = false
}
</script>
<template>
    <template v-if="ready">
        <div class="flex flex-wrap items-end justify-between gap-3">
            <div>
                <h1 class="m-0 text-xl font-semibold">{{ t('settings.sections.programming') }}</h1>
                <p class="mt-1 mb-0 text-muted">{{ t('settings.programming.intro') }}</p>
            </div>
            <span v-if="restarts" class="inline-flex items-center gap-2 text-[13px] text-accent-text">
                <i class="bi bi-arrow-repeat" aria-hidden="true" />{{ t('settings.restartsOnSave') }}
            </span>
        </div>

        <SectionCard :title="t('settings.programming.what')">
            <RadioCards
                v-model="configStore.playout.processing.mode"
                :options="modes"
                :label="t('settings.programming.what')"
            />
        </SectionCard>

        <SectionCard :title="t('settings.programming.day')">
            <div class="grid grid-cols-1 sm:grid-cols-2 gap-3.5 max-w-2xl">
                <label class="field-label">
                    {{ t('settings.programming.dayStart') }}
                    <input
                        v-model.trim="configStore.playout.playlist.day_start"
                        class="field-input font-mono"
                        :class="dayStartValid ? '' : 'border-error!'"
                        placeholder="06:00:00"
                    />
                    <span class="field-hint">{{
                        dayStartValid ? dayExample : t('settings.programming.timeFormat')
                    }}</span>
                </label>
                <label class="field-label">
                    {{ t('settings.programming.length') }}
                    <input
                        v-model.trim="configStore.playout.playlist.length"
                        class="field-input font-mono"
                        :class="lengthValid ? '' : 'border-error!'"
                        placeholder="24:00:00"
                    />
                    <span v-if="!lengthValid" class="field-hint">{{ t('settings.programming.timeFormat') }}</span>
                </label>
            </div>
            <ToggleRow
                v-model="configStore.playout.playlist.infinit"
                :label="t('settings.programming.infinite')"
                :hint="t('settings.programming.infiniteHint')"
            />
        </SectionCard>

        <SectionCard :title="t('settings.programming.gaps')">
            <label class="field-label max-w-2xl">
                {{ t('settings.programming.filler') }}
                <span class="flex gap-2">
                    <input
                        v-model.trim="configStore.playout.storage.filler"
                        class="field-input font-mono text-[13px]"
                        spellcheck="false"
                    />
                    <button class="btn-quiet flex-none" @click="picking = true">{{ t('settings.choose') }}</button>
                </span>
                <span class="field-hint">{{ t('settings.programming.fillerHint') }}</span>
            </label>
            <ToggleRow
                v-model="configStore.playout.storage.shuffle"
                :label="t('settings.programming.shuffle')"
                :hint="t('settings.programming.shuffleHint')"
            />
        </SectionCard>

        <SectionCard :title="t('settings.programming.sync')" :description="t('settings.programming.syncHint')">
            <label class="field-label max-w-[200px]">
                {{ t('settings.programming.limit') }}
                <UnitInput v-model.number="configStore.playout.general.stop_threshold" unit="s" type="number" min="3" />
            </label>
        </SectionCard>

        <SaveBar
            :changes="changes"
            :also-saves="alsoSaves"
            :saving="settings.saving"
            :save-label="saveLabel"
            @save="dayStartValid && lengthValid && save()"
            @discard="discard"
        />

        <GenericModal
            :show="picking"
            :title="t('settings.programming.filler')"
            hide-buttons
            :modal-action="() => (picking = false)"
        >
            <div class="w-[min(520px,90vw)] max-h-[60vh] flex flex-col">
                <StoragePicker @pick="pickFiller" />
            </div>
        </GenericModal>
    </template>
</template>
