<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'

import SaveBar from '@/components/settings/SaveBar.vue'
import SectionCard from '@/components/settings/SectionCard.vue'
import GenericModal from '@/components/utils/GenericModal.vue'
import { authFetch } from '@/composables/authFetch'
import { usePlayoutPage } from '@/composables/settingsPage'
import { useAuth } from '@/stores/auth'
import { useIndex } from '@/stores/index'
import { useMedia } from '@/stores/media'
import { usePlaylist } from '@/stores/playlist'

/**
 * The channels of the server, for global admins: the list, a new channel,
 * the folders of the one picked in the menu, and deleting it.
 */
const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const authStore = useAuth()
const indexStore = useIndex()
const mediaStore = useMedia()
const playlistStore = usePlaylist()
const { changes, alsoSaves, saveLabel, save, discard, settings, configStore } = usePlayoutPage('channels')

const showNew = ref(false)
const newName = ref('')
const showDelete = ref(false)

const draft = computed(() => settings.channelDraft)

function withoutId(path: string) {
    return path.replace(/\/\d+\/?$/, '')
}

async function addChannel(confirm: boolean) {
    showNew.value = false

    const base = configStore.channels[0]

    if (!confirm || !base || !newName.value.trim()) {
        newName.value = ''
        return
    }

    const id = Math.max(...configStore.channels.map((channel) => channel.id)) + 1
    const channel = {
        name: newName.value.trim(),
        // The Player shows the direct preview; an outside address is optional.
        preview_url: '',
        extra_extensions: base.extra_extensions,
        active: false,
        public: `${withoutId(base.public)}/${id}`,
        playlists: `${withoutId(base.playlists)}/${id}`,
        storage: `${withoutId(base.storage)}/${id}`,
        last_date: null,
        time_shift: 0,
        timezone: base.timezone ?? configStore.timezone,
    }

    newName.value = ''

    try {
        const created = await authFetch<Channel>('/api/channel', {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify(channel),
        })

        await configStore.getChannelConfig()
        await router.replace({ path: route.path, query: { ...route.query, channel: created.id } })
        indexStore.msgAlert('success', t('settings.channelCreated', { name: created.name }), 2)
    } catch (e: any) {
        indexStore.msgAlert('error', e?.data ?? t('config.updateChannelFailed'), 4)
    }
}

async function deleteChannel(confirm: boolean) {
    showDelete.value = false

    const id = draft.value?.id

    if (!confirm || !id || id === configStore.channels[0]?.id) {
        return
    }

    try {
        await authFetch(`/api/channel/${id}`, { method: 'DELETE', headers: authStore.authHeader })
        await configStore.getChannelConfig()

        const first = configStore.channels[0]?.id
        await router.replace({ path: route.path, query: { ...route.query, channel: first } })
        await mediaStore.getTree('')
        indexStore.msgAlert('success', t('config.deleteChannelSuccess'), 2)
    } catch {
        indexStore.msgAlert('error', t('config.deleteChannelFailed'), 3)
    }
}

function channelStatus(channel: Channel & { active?: boolean }) {
    return channel.id === configStore.channels[configStore.i]?.id ? playlistStore.playoutIsRunning : channel.active
}
</script>
<template>
    <template v-if="draft">
        <div>
            <h1 class="m-0 text-xl font-semibold">{{ t('settings.sections.channels') }}</h1>
            <p class="mt-1 mb-0 text-muted">{{ t('settings.channels.intro') }}</p>
        </div>

        <SectionCard :title="t('settings.channels.list')">
            <template #aside>
                <button class="btn-quiet" @click="showNew = true">+ {{ t('settings.channels.newChannel') }}</button>
            </template>
            <ul class="flex flex-col">
                <li
                    v-for="channel in configStore.channels"
                    :key="channel.id"
                    class="flex flex-wrap items-center gap-3 py-2.5 border-t border-line first:border-t-0"
                >
                    <RouterLink
                        :to="{ path: route.path, query: { ...route.query, channel: channel.id } }"
                        class="font-semibold flex-auto hover:text-accent-text"
                    >
                        {{ channel.name }}
                    </RouterLink>
                    <span class="text-xs text-muted">
                        {{ t('settings.channels.channelNumber', { id: channel.id })
                        }}<template v-if="channel.id === draft.id"> · {{ t('settings.channels.thisOne') }}</template>
                    </span>
                    <span
                        class="inline-flex items-center gap-1.5 text-[13px]"
                        :class="channelStatus(channel) ? 'text-on-air-text' : 'text-muted'"
                    >
                        <span
                            class="dot"
                            :class="channelStatus(channel) ? 'bg-[#ff5a5f]' : 'bg-subtle'"
                            aria-hidden="true"
                        />
                        {{ channelStatus(channel) ? t('settings.channels.onAir') : t('settings.channels.stopped') }}
                    </span>
                </li>
            </ul>
        </SectionCard>

        <SectionCard
            :title="t('settings.channels.folders', { name: draft.name })"
            :description="t('settings.channels.foldersHint')"
        >
            <p v-if="configStore.playout?.storage?.shared_storage" class="m-0 text-[13px] text-accent-text">
                <i class="bi bi-exclamation-triangle me-1" aria-hidden="true" />{{ t('config.sharedStorage') }}
            </p>
            <div class="grid grid-cols-1 md:grid-cols-3 gap-3.5">
                <label class="field-label">
                    {{ t('settings.channels.storage') }}
                    <input v-model="draft.storage" class="field-input font-mono text-[13px]" spellcheck="false" />
                </label>
                <label class="field-label">
                    {{ t('settings.channels.playlists') }}
                    <input v-model="draft.playlists" class="field-input font-mono text-[13px]" spellcheck="false" />
                </label>
                <label class="field-label">
                    {{ t('settings.channels.public') }}
                    <input v-model="draft.public" class="field-input font-mono text-[13px]" spellcheck="false" />
                </label>
            </div>
        </SectionCard>

        <SectionCard danger>
            <div class="flex flex-wrap items-center gap-x-5 gap-y-3">
                <div class="flex-[1_1_320px]">
                    <h2 class="m-0 text-base font-semibold">{{ t('settings.channels.deleteTitle') }}</h2>
                    <p class="mt-0.5 mb-0 text-muted text-[13px]">{{ t('settings.channels.deleteHint') }}</p>
                </div>
                <button
                    class="btn-quiet border-[#5a2a2d]! text-[#ff9da0]!"
                    :disabled="draft.id === configStore.channels[0]?.id"
                    @click="showDelete = true"
                >
                    {{ t('settings.channels.deleteButton') }}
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

        <GenericModal
            :show="showNew"
            :title="t('settings.channels.newChannel')"
            :ok-label="t('settings.channels.create')"
            :ok-disabled="!newName.trim()"
            :modal-action="addChannel"
        >
            <div class="flex flex-col gap-3 w-[min(380px,85vw)]">
                <label class="field-label">
                    {{ t('settings.general.name') }}
                    <input v-model="newName" class="field-input" @keydown.enter="addChannel(true)" />
                </label>
                <p class="m-0 text-[13px] text-muted">{{ t('settings.channels.newChannelHint') }}</p>
            </div>
        </GenericModal>

        <GenericModal
            :show="showDelete"
            :title="t('settings.channels.deleteTitle')"
            :ok-label="t('settings.channels.deleteButton')"
            danger
            :modal-action="deleteChannel"
        >
            <p class="m-0 max-w-sm">{{ t('settings.channels.deleteQuestion', { name: draft.name }) }}</p>
        </GenericModal>
    </template>
</template>
