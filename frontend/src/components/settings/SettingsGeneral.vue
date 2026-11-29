<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import SaveBar from '@/components/settings/SaveBar.vue'
import SectionCard from '@/components/settings/SectionCard.vue'
import { usePlayoutPage } from '@/composables/settingsPage'
import { useAuth } from '@/stores/auth'

const { t } = useI18n()
const authStore = useAuth()
const { changes, alsoSaves, saveLabel, save, discard, settings } = usePlayoutPage('general')

const draft = computed(() => settings.channelDraft)
const canEdit = computed(() => authStore.role !== 'user')

let zoneCache: { zone: string; label: string }[] | null = null

const zones = computed(() => {
    if (!zoneCache) {
        const now = new Date()

        zoneCache = Intl.supportedValuesOf('timeZone').map((zone) => {
            let offset = ''

            try {
                offset =
                    new Intl.DateTimeFormat('en', { timeZone: zone, timeZoneName: 'shortOffset' })
                        .formatToParts(now)
                        .find((part) => part.type === 'timeZoneName')
                        ?.value.replace('GMT', 'UTC')
                        .replace('-', '−') ?? ''
            } catch {
                // Some engines know zones they cannot format.
            }

            return { zone, label: offset ? `${zone} (${offset === 'UTC' ? 'UTC' : offset})` : zone }
        })
    }

    return zoneCache
})
</script>
<template>
    <template v-if="draft">
        <div>
            <h1 class="m-0 text-xl font-semibold">{{ t('settings.sections.general') }}</h1>
            <p class="mt-1 mb-0 text-muted">{{ t('settings.general.intro', { name: draft.name }) }}</p>
        </div>

        <SectionCard :title="t('settings.general.channel')">
            <div class="grid grid-cols-1 md:grid-cols-2 gap-3.5">
                <label class="field-label">
                    {{ t('settings.general.name') }}
                    <input v-model="draft.name" class="field-input" :disabled="!canEdit" />
                </label>
                <label class="field-label">
                    {{ t('settings.general.timezone') }}
                    <select v-model="draft.timezone" class="field-input" :disabled="!canEdit">
                        <option v-for="zone in zones" :key="zone.zone" :value="zone.zone">{{ zone.label }}</option>
                    </select>
                    <span class="field-hint">{{ t('settings.general.timezoneHint') }}</span>
                </label>
                <label class="field-label md:col-span-2">
                    {{ t('settings.general.previewUrl') }}
                    <input
                        v-model="draft.preview_url"
                        class="field-input font-mono text-[13px]"
                        :disabled="!canEdit"
                        spellcheck="false"
                    />
                    <span class="field-hint">{{ t('settings.general.previewUrlHint') }}</span>
                </label>
            </div>
        </SectionCard>

        <SaveBar
            v-if="canEdit"
            :changes="changes"
            :also-saves="alsoSaves"
            :saving="settings.saving"
            :save-label="saveLabel"
            @save="save"
            @discard="discard"
        />
    </template>
</template>
