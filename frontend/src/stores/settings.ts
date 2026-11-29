import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { cloneDeep } from 'es-toolkit/object'

import { authFetch } from '@/composables/authFetch'
import { type AreaName, useAuth } from '@/stores/auth'
import { countChanges } from '@/composables/diff'
import { useConfig } from '@/stores/config'
import { usePlaylist } from '@/stores/playlist'

export type SettingsSectionName =
    | 'general'
    | 'programming'
    | 'output'
    | 'audio'
    | 'breaks'
    | 'recording'
    | 'media'
    | 's3'
    | 'alerts'
    | 'logging'
    | 'remote'
    | 'logo'
    | 'channels'
    | 'users'
    | 'activity'
    | 'server'
    | 'updates'

export interface SettingsSection {
    name: SettingsSectionName
    group: 'channel' | 'system'
    roles: string[]
    /** An operator sees the page only with this area (`auth.canUse`). */
    area?: AreaName
    /** Parts of the channel configuration this page edits. */
    keys: string[]
    /** Fields of the channel itself (`/api/channel`) this page edits. */
    channelFields?: ChannelField[]
    /** Saving these parts restarts the playout. */
    restarts?: boolean
    /** Edited in another tab (Grafismo), so not listed in Configurações. */
    elsewhere?: string
}

const ALL = ['global_admin', 'channel_admin', 'user']
const ADMINS = ['global_admin', 'channel_admin']
const PROCESSING_GRAPHICS_KEYS = [
    'add_logo',
    'logo',
    'logo_scale',
    'logo_opacity',
    'logo_position',
    'vtt_enable',
    'vtt_dummy',
    'vtt_name',
    'vtt_language',
    'vtt_default',
    'guide_logo',
    'logo_key',
    'logo_transition_in',
    'logo_transition_out',
    'logo_transition_seconds',
    'lshape',
    'lshape_scale',
    'lshape_corner',
    'graphics_scenes',
].map((key) => `processing.${key}`)

/** In the order of the menu. */
export const SETTINGS_SECTIONS: SettingsSection[] = [
    { name: 'general', group: 'channel', roles: ALL, keys: [], channelFields: ['name', 'timezone', 'preview_url'] },
    {
        name: 'programming',
        group: 'channel',
        roles: ADMINS,
        keys: ['playlist', 'processing.mode', 'storage.filler', 'storage.shuffle', 'general.stop_threshold'],
        restarts: true,
    },
    { name: 'output', group: 'channel', roles: ADMINS, keys: ['output', 'extra_outputs'], restarts: true },
    { name: 'audio', group: 'channel', roles: ADMINS, keys: ['audio', 'logging.detect_silence'] },
    { name: 'breaks', group: 'channel', roles: ADMINS, keys: ['scte35'], restarts: true },
    { name: 'recording', group: 'channel', roles: ADMINS, keys: ['recording'] },
    {
        name: 'media',
        group: 'channel',
        roles: ADMINS,
        keys: ['storage.extensions', 'storage.convert_uploads'],
        channelFields: ['extra_extensions'],
        restarts: true,
    },
    // Saved on its own page, with its own secret key: not in the channel configuration.
    { name: 's3', group: 'channel', roles: ADMINS, keys: [] },
    { name: 'alerts', group: 'channel', roles: ADMINS, keys: ['mail', 'notification'] },
    // Every user reads the log; admins also choose what it shows.
    {
        name: 'logging',
        group: 'channel',
        roles: ALL,
        keys: ['logging.media_level', 'logging.ingest_level', 'logging.ignore_lines'],
        area: 'log',
    },
    { name: 'remote', group: 'channel', roles: ADMINS, keys: ['task'] },
    // Keep the section identifier stable for existing dirty/save and translation contracts.
    { name: 'logo', group: 'channel', roles: ADMINS, keys: PROCESSING_GRAPHICS_KEYS, elsewhere: '/graphics' },
    {
        name: 'channels',
        group: 'system',
        roles: ['global_admin'],
        keys: [],
        channelFields: ['storage', 'playlists', 'public'],
    },
    { name: 'users', group: 'system', roles: ALL, keys: [] },
    { name: 'activity', group: 'system', roles: ['global_admin'], keys: [] },
    { name: 'server', group: 'system', roles: ['global_admin'], keys: [] },
    { name: 'updates', group: 'system', roles: ['global_admin'], keys: [] },
]

export function getPath(source: unknown, path: string): unknown {
    return path
        .split('.')
        .reduce<unknown>((value, key) => (value as Record<string, unknown> | undefined)?.[key], source)
}

function setPath(target: Record<string, unknown>, path: string, value: unknown) {
    const keys = path.split('.')
    const last = keys.pop() as string
    const parent = keys.reduce<Record<string, unknown>>((node, key) => node[key] as Record<string, unknown>, target)

    parent[last] = value
}

/**
 * The fields of a channel the General page edits. The others (`active`,
 * `last_date`, `time_shift`) follow the playout and change on their own.
 */
const CHANNEL_FIELDS = [
    'name',
    'preview_url',
    'extra_extensions',
    'public',
    'playlists',
    'storage',
    'timezone',
] as const

export type ChannelField = (typeof CHANNEL_FIELDS)[number]

/** Edits in `draft` against the `saved` channel, in `fields` or all of them. */
export function countChannelChanges(
    draft: Channel,
    saved: Channel,
    fields: readonly ChannelField[] = CHANNEL_FIELDS,
): number {
    return fields.reduce((sum, field) => sum + countChanges(draft[field], saved[field]), 0)
}

/** Shared state of the settings pages: what changed and how to save it. */
export const useSettings = defineStore('settings', () => {
    const configStore = useConfig()
    const authStore = useAuth()

    const channelDraft = ref<Channel | null>(null)
    const saving = ref(false)
    /** Saved changes that only take effect after a playout restart. */
    const restartPending = ref(false)

    const visibleSections = computed(() =>
        SETTINGS_SECTIONS.filter(
            (section) => section.roles.includes(authStore.role) && (!section.area || authStore.canUse(section.area)),
        ),
    )

    /** Edits of the channel itself on page `name`, or on every page. */
    function channelChanges(name?: SettingsSectionName): number {
        const saved = configStore.channels[configStore.i]
        const fields = name ? (SETTINGS_SECTIONS.find((item) => item.name === name)?.channelFields ?? []) : undefined

        return channelDraft.value && saved && channelDraft.value.id === saved.id
            ? countChannelChanges(channelDraft.value, saved, fields)
            : 0
    }

    /** Edits of the channel configuration on page `name`. */
    function configChanges(name: SettingsSectionName): number {
        const section = SETTINGS_SECTIONS.find((item) => item.name === name)

        if (!section || !configStore.playout?.output) {
            return 0
        }

        return section.keys.reduce(
            (sum, key) => sum + countChanges(getPath(configStore.playout, key), getPath(configStore.playoutSaved, key)),
            0,
        )
    }

    function sectionChanges(name: SettingsSectionName): number {
        return channelChanges(name) + configChanges(name)
    }

    const changedSections = computed(() =>
        visibleSections.value.filter((section) => sectionChanges(section.name) > 0).map((section) => section.name),
    )

    function discardSection(name: SettingsSectionName) {
        const section = SETTINGS_SECTIONS.find((item) => item.name === name)
        const saved = configStore.channels[configStore.i]

        if (channelDraft.value && saved && channelDraft.value.id === saved.id) {
            for (const field of section?.channelFields ?? []) {
                ;(channelDraft.value as unknown as Record<string, unknown>)[field] = cloneDeep(saved[field])
            }
        }

        for (const key of section?.keys ?? []) {
            setPath(
                configStore.playout as unknown as Record<string, unknown>,
                key,
                cloneDeep(getPath(configStore.playoutSaved, key)),
            )
        }
    }

    /** Save the whole channel configuration; every playout page shares it. */
    async function savePlayout(restartAfter = false): Promise<void> {
        saving.value = true

        try {
            const update = await configStore.setPlayoutConfig(configStore.playout)
            const id = configStore.channels[configStore.i]?.id
            const status = await authFetch<string>(`/api/control/${id}/process`, {
                method: 'POST',
                headers: { ...configStore.contentType, ...authStore.authHeader },
                body: JSON.stringify({ command: 'status' }),
            }).catch(() => '')

            await configStore.getPlayoutConfig()
            await configStore.getPlayoutOutputs()

            if (status === 'active' && update.requires_restart) {
                if (restartAfter) {
                    await configStore.restart(true)
                    restartPending.value = false
                } else {
                    restartPending.value = true
                }
            }
        } finally {
            saving.value = false
        }
    }

    /** Save the edits of the channel itself; every channel page shares them. */
    async function saveChannel(): Promise<void> {
        const channel = channelDraft.value

        if (!channel) {
            return
        }

        const oldTimezone = configStore.timezone

        await authFetch(`/api/channel/${channel.id}`, {
            method: 'PATCH',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify(channel),
        })

        // The saved fields from the copy; the playout's own (running, last
        // date) stay as the server last said.
        const saved = configStore.channels[configStore.i]
        configStore.channels[configStore.i] = {
            ...cloneDeep(channel),
            active: saved?.active,
            last_date: saved?.last_date,
            time_shift: saved?.time_shift,
        }
        channelDraft.value = cloneDeep(configStore.channels[configStore.i] ?? channel)
        configStore.timezone = channel.timezone || 'UTC'

        if (oldTimezone !== configStore.timezone && usePlaylist().playoutIsRunning) {
            restartPending.value = true
        }

        await configStore.getPlayoutConfig()
    }

    async function restartPlayout() {
        await configStore.restart(true)
        restartPending.value = false
    }

    return {
        channelDraft,
        saving,
        restartPending,
        visibleSections,
        changedSections,
        channelChanges,
        configChanges,
        sectionChanges,
        discardSection,
        saveChannel,
        savePlayout,
        restartPlayout,
    }
})
