<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import SaveBar from '@/components/settings/SaveBar.vue'
import SectionCard from '@/components/settings/SectionCard.vue'
import { usePlayoutPage } from '@/composables/settingsPage'

/** A program of the user's that runs on every clip change. */
const { t } = useI18n()
const { ready, changes, alsoSaves, saveLabel, save, discard, settings, configStore } = usePlayoutPage('remote')
</script>
<template>
    <template v-if="ready">
        <SectionCard :title="t('settings.remote.task.title')" :description="t('settings.remote.task.hint')">
            <template #aside>
                <input
                    v-model="configStore.playout.task.enable"
                    type="checkbox"
                    role="switch"
                    class="toggle toggle-accent"
                    :aria-label="t('settings.remote.task.run')"
                />
            </template>
            <label class="field-label max-w-2xl" :class="configStore.playout.task.enable ? '' : 'opacity-60'">
                {{ t('settings.remote.task.program') }}
                <input
                    v-model.trim="configStore.playout.task.path"
                    class="field-input font-mono text-[13px]"
                    placeholder="/data/scripts/on-clip-change.sh"
                    spellcheck="false"
                />
            </label>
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
