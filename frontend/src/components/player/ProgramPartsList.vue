<script setup lang="ts">
import { computed, toRef } from 'vue'
import { useI18n } from 'vue-i18n'

import { clockTime, fileName, lengthLabel } from '@/composables/player'
import { type ProgramPart, partAt, partName, useProgramParts } from '@/composables/programParts'

/** The blocks and breaks of an assembled program in the playlist, with when each airs. */
const props = defineProps<{
    /** The playlist source of the program file. */
    source: string
    /** When the program starts, in playlist seconds. */
    begin: number
    /** Seconds into the program while it is on air; null otherwise. */
    position: number | null
}>()

const { t } = useI18n()
const { parts, loading } = useProgramParts(toRef(props, 'source'))

const current = computed(() => (props.position === null ? -1 : partAt(parts.value, props.position)))

const PART_TEXT = { block: 'text-accent-text', break: 'text-after-clip', live: 'text-live' }

function detail(part: ProgramPart): string {
    return part.kind === 'break'
        ? t('onair.part.commercials', { count: part.clips }, part.clips)
        : fileName(part.source)
}
</script>

<template>
    <p v-if="loading" class="m-0 mt-1 text-xs text-muted">{{ t('onair.part.loading') }}</p>
    <p v-else-if="!parts.length" class="m-0 mt-1 text-xs text-muted">{{ t('onair.part.unreadable') }}</p>
    <ol v-else class="m-0 mt-1 p-0 list-none flex flex-col gap-0.5 text-xs w-full" :aria-label="t('onair.part.list')">
        <li
            v-for="(part, index) in parts"
            :key="index"
            class="flex items-baseline gap-2.5 min-w-0"
            :class="index < current ? 'text-subtle' : ''"
        >
            <span class="font-mono tabular flex-none whitespace-nowrap">{{ clockTime(begin + part.start) }}</span>
            <span class="flex-none" :class="index === current ? `font-semibold ${PART_TEXT[part.kind]}` : ''">
                {{ partName(t, parts, part) }}
            </span>
            <span class="truncate text-muted" :title="part.source">{{ detail(part) }}</span>
            <span class="font-mono tabular text-muted flex-none ms-auto">{{ lengthLabel(part.length) }}</span>
            <span
                v-if="index === current"
                class="bg-on-air text-white text-[10px] font-semibold tracking-wider px-1.5 rounded flex-none"
            >
                {{ t('nav.onAir') }}
            </span>
        </li>
    </ol>
</template>
