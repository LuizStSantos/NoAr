<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import { sourceKind } from '@/composables/generator'
import { baseName } from '@/composables/storage'

/*
 * What a day or a block takes its clips (or its idents) from: folders, files
 * and programs, each with a button to take it out, and one to add more.
 */
defineProps<{
    paths: string[]
    addLabel: string
    /** The picker for this list is open. */
    expanded: boolean
}>()

const emit = defineEmits<{ remove: [path: string]; add: [] }>()

const { t } = useI18n()

const icons = { folder: 'bi-folder2', file: 'bi-film', program: 'bi-collection-play' }
</script>

<template>
    <div class="flex flex-wrap gap-1.5 items-center min-h-10">
        <span
            v-for="path in paths"
            :key="path"
            class="inline-flex items-center gap-1 bg-base-300 text-base-content rounded-md ps-2 text-[13px] max-w-full"
            :title="path"
        >
            <i class="bi text-muted" :class="icons[sourceKind(path)]" aria-hidden="true" />
            <span class="truncate">{{ baseName(path) }}</span>
            <button
                type="button"
                class="btn-icon min-w-6 min-h-6 text-muted"
                :aria-label="t('generator.removeFolder', { name: baseName(path) })"
                @click="emit('remove', path)"
            >
                <i class="bi bi-x" aria-hidden="true" />
            </button>
        </span>
        <button
            type="button"
            class="border border-dashed border-accent/50 text-accent-text rounded-md px-2 min-h-8 text-[13px] bg-transparent cursor-pointer"
            :aria-expanded="expanded"
            @click="emit('add')"
        >
            + {{ addLabel }}
        </button>
    </div>
</template>
