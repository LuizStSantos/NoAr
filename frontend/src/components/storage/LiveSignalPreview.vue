<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import LiveVideo from '@/components/player/LiveVideo.vue'
import { useAuth } from '@/stores/auth'

/**
 * Watch a live's signal before it airs. The server opens the input the way
 * the air opens it and sends a light copy (640×360). The air comes first:
 * the copy closes when the air opens a live.
 */
const props = defineProps<{ channelId: number | undefined; path: string }>()

const { t } = useI18n()
const authStore = useAuth()

/** The first picture takes as long as the source takes to answer, up to 15 s on the server. */
const START_SECONDS = 20

const state = ref<'connecting' | 'playing' | 'failed'>('connecting')
const failure = ref('')
const muted = ref(true)
/** Opens the stream again from the start. */
const attempt = ref(0)

const src = computed(() =>
    props.channelId === undefined
        ? ''
        : `/api/schedule/${props.channelId}/lives/preview?path=${encodeURIComponent(props.path)}`,
)

function failed(_reason: string, status?: number) {
    state.value = 'failed'
    failure.value =
        status === 409
            ? t('storage.live.signal.onAir')
            : status === 429
              ? t('storage.live.signal.busy')
              : t('storage.live.signal.failed')
}

function retry() {
    state.value = 'connecting'
    failure.value = ''
    attempt.value++
}
</script>
<template>
    <div class="w-5xl max-w-full flex flex-col gap-3">
        <div class="relative w-full aspect-video bg-black rounded-field overflow-hidden">
            <LiveVideo
                v-if="state !== 'failed' && src"
                :key="attempt"
                :src="src"
                direct
                :token="authStore.jwtToken"
                :muted="muted"
                :start-seconds="START_SECONDS"
                @playing="state = 'playing'"
                @failed="failed"
            />
            <div
                v-if="state !== 'playing'"
                class="absolute inset-0 grid place-items-center p-6 text-center text-[13px] text-white/75"
            >
                <span v-if="state === 'connecting'" role="status">
                    <i class="bi bi-broadcast me-1.5" aria-hidden="true" />{{ t('storage.live.signal.connecting') }}
                </span>
                <span v-else><i class="bi bi-camera-video-off text-2xl" aria-hidden="true" /></span>
            </div>
        </div>
        <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
            <button
                v-if="state !== 'failed'"
                type="button"
                class="btn-quiet min-h-9"
                :aria-pressed="!muted"
                @click="muted = !muted"
            >
                <i class="bi" :class="muted ? 'bi-volume-mute' : 'bi-volume-up'" aria-hidden="true" />
                {{ muted ? t('storage.live.signal.listen') : t('storage.live.signal.mute') }}
            </button>
            <span class="flex-[1_1_320px] text-[13px] text-muted">{{ t('storage.live.signal.hint') }}</span>
        </div>
        <p v-if="state === 'failed'" class="m-0 flex flex-wrap items-center gap-x-3 gap-y-2 text-[13px]" role="alert">
            <span class="text-error">{{ failure }}</span>
            <button type="button" class="btn-quiet min-h-8 text-xs" @click="retry">
                <i class="bi bi-arrow-clockwise" aria-hidden="true" />{{ t('storage.live.signal.retry') }}
            </button>
        </p>
    </div>
</template>
