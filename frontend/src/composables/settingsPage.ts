import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import { countChanges } from '@/composables/diff'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { usePlaylist } from '@/stores/playlist'
import { SETTINGS_SECTIONS, useSettings, type SettingsSectionName } from '@/stores/settings'

/**
 * Save and discard for a settings page that edits the channel configuration,
 * the channel itself (name, folders...) or both. Saving keeps every page's
 * edits: the configuration and the channel are each saved whole.
 */
export function usePlayoutPage(name: SettingsSectionName) {
    const { t } = useI18n()
    const configStore = useConfig()
    const indexStore = useIndex()
    const playlistStore = usePlaylist()
    const settings = useSettings()

    const section = SETTINGS_SECTIONS.find((item) => item.name === name)
    const ready = computed(() => Boolean(configStore.playout?.output))
    const changes = computed(() => settings.sectionChanges(name))
    const alsoSaves = computed(() =>
        settings.changedSections.filter((other) => other !== name).map((other) => t(`settings.sections.${other}`)),
    )
    /** Pages whose changes need a restart restart the playout right away. */
    const restarts = computed(() => Boolean(section?.restarts) && playlistStore.playoutIsRunning)
    const saveLabel = computed(() => (restarts.value ? t('settings.saveAndRestart') : t('settings.save')))

    async function save() {
        try {
            // The configuration first: saving the channel reads it again.
            if (countChanges(configStore.playout, configStore.playoutSaved) > 0) {
                await settings.savePlayout(restarts.value)
            }
            if (settings.channelChanges() > 0) {
                await settings.saveChannel()
            }
            indexStore.msgAlert('success', t('settings.saved'), 2)
        } catch (error: any) {
            indexStore.msgAlert('error', error?.data ?? (error instanceof Error ? error.message : String(error)), 4)
        }
    }

    function discard() {
        settings.discardSection(name)

        for (const other of settings.changedSections) {
            settings.discardSection(other)
        }
    }

    return { ready, changes, alsoSaves, restarts, saveLabel, save, discard, settings, configStore }
}
