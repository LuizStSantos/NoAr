<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import SaveBar from '@/components/settings/SaveBar.vue'
import SectionCard from '@/components/settings/SectionCard.vue'
import { usePlayoutPage } from '@/composables/settingsPage'

/** What the channel's log shows, under the log itself; for admins. */
const { t } = useI18n()
const { ready, changes, alsoSaves, saveLabel, save, discard, settings, configStore } = usePlayoutPage('logging')

const LOG_LEVELS = ['INFO', 'WARNING', 'ERROR']

const logging = computed(() => configStore.playout.logging)
const ignoreLines = computed(() => logging.value.ignore_lines)

function updateLine(index: number, value: string) {
    logging.value.ignore_lines = ignoreLines.value.map((line, position) => (position === index ? value : line))
}

function addLine() {
    logging.value.ignore_lines = [...ignoreLines.value, '']
}

function removeLine(index: number) {
    logging.value.ignore_lines = ignoreLines.value.filter((_, position) => position !== index)
}
</script>
<template>
    <template v-if="ready">
        <SectionCard :title="t('settings.logging.settings')" :description="t('settings.logging.settingsHint')">
            <div class="grid grid-cols-1 sm:grid-cols-2 gap-3.5 max-w-2xl">
                <label class="field-label">
                    {{ t('settings.logging.mediaLevel') }}
                    <select v-model="logging.media_level" class="field-input">
                        <option v-for="level in LOG_LEVELS" :key="level" :value="level">
                            {{ t(`settings.logLevels.${level}`) }}
                        </option>
                    </select>
                </label>
                <label class="field-label">
                    {{ t('settings.logging.ingestLevel') }}
                    <select v-model="logging.ingest_level" class="field-input">
                        <option v-for="level in LOG_LEVELS" :key="level" :value="level">
                            {{ t(`settings.logLevels.${level}`) }}
                        </option>
                    </select>
                </label>
            </div>
            <div
                class="flex flex-col gap-2 max-w-2xl"
                role="group"
                aria-labelledby="log-ignore-title"
                aria-describedby="log-ignore-hint"
            >
                <span id="log-ignore-title" class="text-xs text-muted">{{ t('settings.logging.ignore') }}</span>
                <span id="log-ignore-hint" class="field-hint">{{ t('settings.logging.ignoreHint') }}</span>
                <div v-for="(line, index) in ignoreLines" :key="index" class="flex gap-2">
                    <input
                        :value="line"
                        class="field-input font-mono text-[13px] min-h-9.5"
                        :aria-label="t('settings.logging.ignoredText')"
                        spellcheck="false"
                        @input="updateLine(index, ($event.target as HTMLInputElement).value)"
                    />
                    <button class="btn-icon" :aria-label="t('settings.logging.removeText')" @click="removeLine(index)">
                        <i class="bi bi-x-lg" aria-hidden="true" />
                    </button>
                </div>
                <button class="link-accent self-start min-h-8" @click="addLine">
                    + {{ t('settings.logging.addText') }}
                </button>
            </div>
        </SectionCard>

        <SaveBar
            :changes="changes"
            :also-saves="alsoSaves"
            :saving="settings.saving"
            :save-label="saveLabel"
            @save="save"
            @discard="discard"
        />
    </template>
</template>
