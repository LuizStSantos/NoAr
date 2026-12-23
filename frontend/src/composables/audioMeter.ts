import { computed } from 'vue'
import { useI18n } from 'vue-i18n'

import { meterPercent } from '@/composables/player'
import { usePlaylist } from '@/stores/playlist'

/** The output's loudness in words, and its RMS and peak levels as meter widths (0-100). */
export function useAudioMeter() {
    const { t, locale } = useI18n()
    const playlistStore = usePlaylist()

    const loudnessLabel = computed(() => {
        const loudness = playlistStore.loudness
        const level = playlistStore.audioLevel
        const format = (value: number) =>
            `${value < 0 ? '−' : ''}${Math.abs(value).toLocaleString(locale.value, {
                minimumFractionDigits: 1,
                maximumFractionDigits: 1,
            })}`

        if (loudness?.short_term_lufs !== null && loudness?.short_term_lufs !== undefined) {
            const peak = loudness.true_peak_dbtp ?? level?.peak_db

            return `${format(loudness.short_term_lufs)} LUFS${peak !== null && peak !== undefined ? ` · ${t('onair.peak')} ${format(peak)} dBTP` : ''}`
        }

        if (level) {
            return `${format(level.rms_db)} dB RMS · ${t('onair.peak')} ${format(level.peak_db)} dB`
        }

        return t('onair.noAudio')
    })

    const meters = computed(() => [
        { label: 'RMS', value: meterPercent(playlistStore.audioLevel?.rms_db) },
        { label: t('onair.peakShort'), value: meterPercent(playlistStore.audioLevel?.peak_db) },
    ])

    return { loudnessLabel, meters }
}
