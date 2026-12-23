<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import { useAudioMeter } from '@/composables/audioMeter'

/**
 * The output's audio as two upright bars in a rounded box at the corner of
 * the player's picture, RMS and peak: green, then yellow from −9 dB and red
 * from −3 dB. The loudness in words shows on hover and is its accessible name.
 */
const { t } = useI18n()
const { loudnessLabel, meters } = useAudioMeter()
</script>
<template>
    <span
        role="img"
        :aria-label="`${t('onair.audio')}: ${loudnessLabel}`"
        :title="loudnessLabel"
        class="flex gap-1 p-[5px] rounded-md bg-black/70 ring-1 ring-white/10"
    >
        <span v-for="meter in meters" :key="meter.label" class="relative w-1.5 h-full rounded-[3px] bg-white/20">
            <span class="meter-fill absolute inset-0 rounded-[3px]" :style="{ '--level': `${100 - meter.value}%` }" />
        </span>
    </span>
</template>
<style scoped>
/* The colours stay where they are on the bar; the level shows as much of it as it reaches. */
.meter-fill {
    background: linear-gradient(to top, #3fbf7f 0 85%, #e0b43c 85% 95%, #ff5a5f 95%);
    clip-path: inset(var(--level) 0 0 0 round 3px);
    transition: clip-path 120ms linear;
}
</style>
