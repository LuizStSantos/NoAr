<script setup lang="ts">
import { useI18n } from 'vue-i18n'

/**
 * In place of the library and the playlist on the Player, for an operator
 * without the Playlist page: a frosted drawing of them with a lock, so the
 * page shows that there is more and why it is not theirs. It holds no
 * playlist data and nothing in it can be used.
 */
const { t } = useI18n()

const rows = [72, 56, 64, 48, 70, 52, 60, 44]
</script>
<template>
    <section
        :aria-label="t('onair.playlistLocked')"
        class="relative min-h-80 flex-1 w-full rounded-box overflow-hidden"
        data-testid="playlist-locked"
    >
        <div
            aria-hidden="true"
            class="absolute inset-0 flex gap-4 blur-[5px] opacity-70 select-none pointer-events-none"
        >
            <div class="card-box hidden sm:flex flex-col gap-3 p-4 w-[min(30%,320px)] shrink-0">
                <div class="h-4 w-24 rounded bg-line-strong" />
                <div class="h-9 rounded-field bg-raised" />
                <div
                    v-for="width in rows.slice(0, 6)"
                    :key="width"
                    class="h-3 rounded bg-raised"
                    :style="{ width: `${width}%` }"
                />
            </div>
            <div class="card-box flex-1 flex flex-col gap-3 p-4 min-w-0">
                <div class="flex gap-3">
                    <div class="h-4 w-20 rounded bg-line-strong" />
                    <div class="h-4 w-40 rounded bg-raised" />
                    <div class="h-4 flex-1 rounded bg-raised" />
                </div>
                <div v-for="(width, index) in rows" :key="index" class="flex items-center gap-4">
                    <div class="h-3 w-16 rounded bg-raised" />
                    <div class="h-3 rounded bg-raised" :style="{ width: `${width}%` }" />
                </div>
            </div>
        </div>
        <div class="absolute inset-0 flex items-center justify-center p-4 bg-base-200/30 backdrop-blur-[2px]">
            <div class="card-box max-w-md px-6 py-5 flex flex-col items-center gap-2 text-center shadow-glow">
                <i class="bi bi-lock-fill text-2xl text-muted" aria-hidden="true" />
                <h2 class="m-0 text-[15px] font-semibold">{{ t('onair.playlistLocked') }}</h2>
                <p class="m-0 text-[13px] text-muted">{{ t('onair.playlistLockedText') }}</p>
            </div>
        </div>
    </section>
</template>
