<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import SaveBar from '@/components/settings/SaveBar.vue'
import SectionCard from '@/components/settings/SectionCard.vue'
import ToggleRow from '@/components/settings/ToggleRow.vue'
import { usePlayoutPage } from '@/composables/settingsPage'

/**
 * The files of the channel's storage: which videos can go on air, which
 * other files are listed, and what happens to uploaded videos.
 */
const { t } = useI18n()
const { ready, changes, alsoSaves, restarts, saveLabel, save, discard, settings, configStore } = usePlayoutPage('media')

const newExtension = ref('')

function addExtension() {
    const values = newExtension.value
        .split(/[,;\s]+/)
        .map((value) => value.trim().replace(/^\./, '').toLowerCase())
        .filter(Boolean)

    for (const value of values) {
        if (!configStore.playout.storage.extensions.includes(value)) {
            configStore.playout.storage.extensions.push(value)
        }
    }

    newExtension.value = ''
}

function removeExtension(value: string) {
    configStore.playout.storage.extensions = configStore.playout.storage.extensions.filter((item) => item !== value)
}

/** The channel's other listed extensions, saved comma-separated. */
const otherFiles = computed({
    get: () => {
        const value = settings.channelDraft?.extra_extensions ?? ''

        return (Array.isArray(value) ? value : value.split(','))
            .map((item) => item.trim())
            .filter(Boolean)
            .join(', ')
    },
    set: (value: string) => {
        if (settings.channelDraft) {
            settings.channelDraft.extra_extensions = value
                .split(/[,;\s]+/)
                .map((item) => item.trim().replace(/^\./, ''))
                .filter(Boolean)
                .join(',')
        }
    },
})
</script>
<template>
    <template v-if="ready">
        <div class="flex flex-wrap items-end justify-between gap-3">
            <div>
                <h1 class="m-0 text-xl font-semibold">{{ t('settings.sections.media') }}</h1>
                <p class="mt-1 mb-0 text-muted">{{ t('settings.media.intro') }}</p>
            </div>
            <span v-if="restarts" class="inline-flex items-center gap-2 text-[13px] text-accent-text">
                <i class="bi bi-arrow-repeat" aria-hidden="true" />{{ t('settings.restartsOnSave') }}
            </span>
        </div>

        <SectionCard :title="t('settings.media.files')">
            <div class="flex flex-col gap-2">
                <span class="text-xs text-muted">{{ t('settings.media.extensions') }}</span>
                <div
                    class="flex flex-wrap items-center gap-2 bg-field border border-line-strong rounded-field p-2 min-h-11"
                >
                    <span
                        v-for="extension in configStore.playout.storage.extensions"
                        :key="extension"
                        class="inline-flex items-center gap-1 bg-raised rounded-md ps-2.5 pe-1 py-0.5 font-mono text-[13px]"
                    >
                        {{ extension }}
                        <button
                            class="btn-icon min-w-6 min-h-6 text-xs"
                            :aria-label="t('settings.media.removeExtension', { name: extension })"
                            @click="removeExtension(extension)"
                        >
                            <i class="bi bi-x" aria-hidden="true" />
                        </button>
                    </span>
                    <input
                        v-model="newExtension"
                        class="bg-transparent border-0 outline-none flex-1 min-w-24 font-mono text-[13px] px-1"
                        :placeholder="t('settings.media.addExtension')"
                        :aria-label="t('settings.media.addExtension')"
                        @keydown.enter.prevent="addExtension"
                        @input="newExtension.includes(',') && addExtension()"
                        @blur="addExtension"
                    />
                </div>
                <span class="field-hint">{{ t('settings.media.extensionsHint') }}</span>
            </div>
            <label v-if="settings.channelDraft" class="field-label max-w-2xl">
                {{ t('settings.media.otherFiles') }}
                <input v-model.lazy="otherFiles" class="field-input font-mono text-[13px]" spellcheck="false" />
                <span class="field-hint">{{ t('settings.media.otherFilesHint') }}</span>
            </label>
        </SectionCard>

        <SectionCard :title="t('settings.media.uploads')">
            <ToggleRow
                v-model="configStore.playout.storage.convert_uploads"
                :label="t('settings.media.convertUploads')"
                :hint="
                    t('settings.media.convertUploadsHint', {
                        width: configStore.playout.output?.width,
                        height: configStore.playout.output?.height,
                        fps: configStore.playout.output?.fps,
                    })
                "
            />
        </SectionCard>

        <p class="m-0 text-[13px] text-muted">
            <i class="bi bi-cloud me-1" aria-hidden="true" />{{ t('settings.media.s3') }}
            <RouterLink
                :to="{ name: 'settings-s3', query: { channel: configStore.channels[configStore.i]?.id } }"
                class="link-accent"
            >
                {{ t('settings.media.s3Link') }}
            </RouterLink>
        </p>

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
