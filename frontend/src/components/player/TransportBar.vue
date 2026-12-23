<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import { authFetch } from '@/composables/authFetch'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { usePlaylist } from '@/stores/playlist'

/** `stacked`: a narrow column (the Player with its playlist): the buttons in a grid, icon over label. */
const props = withDefaults(defineProps<{ stacked?: boolean }>(), { stacked: false })

const { t } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()
const playlistStore = usePlaylist()

/** Controls start locked while the channel is on air, so a stray click cannot stop it. */
const locked = ref(playlistStore.playoutIsRunning)
const busy = ref('')

watch(
    () => playlistStore.playoutIsRunning,
    (running) => (locked.value = running),
)

watch(
    () => configStore.i,
    () => (locked.value = playlistStore.playoutIsRunning),
)

const navigationBlocked = computed(() => locked.value || !playlistStore.playoutIsRunning)

function channelId() {
    return configStore.channels[configStore.i]?.id
}

async function processCommand(command: 'start' | 'stop' | 'restart') {
    if (locked.value) {
        return
    }

    busy.value = command

    try {
        await authFetch(`/api/control/${channelId()}/process`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({ command }),
        })

        if (command === 'start') {
            playlistStore.scrollToItem = true
        }
    } catch (e: any) {
        indexStore.msgAlert('error', e?.data ?? e, 3)
    } finally {
        busy.value = ''
    }
}

async function playoutCommand(control: 'back' | 'next' | 'reset') {
    if (locked.value) {
        return
    }

    busy.value = control

    try {
        await authFetch<{ operation?: string; reason?: string }>(`/api/control/${channelId()}/playout`, {
            method: 'POST',
            headers: { ...configStore.contentType, ...authStore.authHeader },
            body: JSON.stringify({ control }),
        })
    } catch (e: any) {
        indexStore.msgAlert('error', e?.data ?? e, 3)
    } finally {
        busy.value = ''
    }
}
</script>
<template>
    <section
        :aria-label="t('onair.controls')"
        class="card-box flex"
        :class="props.stacked ? 'stacked flex-col p-2.5 gap-2' : 'flex-wrap items-center p-3 gap-2.5'"
    >
        <div v-if="props.stacked" class="flex items-center justify-between gap-2 min-h-8 ps-1.5">
            <span class="text-muted text-xs uppercase tracking-[0.08em]">{{ t('onair.controls') }}</span>
            <button
                v-if="!locked"
                type="button"
                class="btn-icon min-h-8 min-w-8"
                :aria-label="t('onair.lockControls')"
                :title="t('onair.lockControlsHint')"
                @click="locked = true"
            >
                <i class="bi bi-unlock" aria-hidden="true" />
            </button>
        </div>
        <!--
            Locked (as it starts while on air): the buttons are frosted under
            a "Controls locked" badge, which unlocks them when clicked; the
            padlock that locks them is gone meanwhile.
        -->
        <div class="relative" :class="props.stacked ? 'flex-1 min-h-0' : 'flex-auto'">
            <div
                role="group"
                :aria-label="t('onair.transport')"
                class="gap-2 transition-[filter,opacity] duration-200"
                :class="[
                    props.stacked ? 'grid grid-cols-3 auto-rows-fr h-full' : 'flex flex-wrap',
                    { 'blur-[3px] opacity-60 select-none': locked },
                ]"
                :inert="locked"
                :aria-hidden="locked ? 'true' : undefined"
            >
                <button class="transport-btn" :disabled="navigationBlocked || !!busy" @click="playoutCommand('back')">
                    <svg
                        width="18"
                        height="18"
                        viewBox="0 0 16 16"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.5"
                        aria-hidden="true"
                    >
                        <path d="M3.5 3v10M12.5 3.5 6 8l6.5 4.5z" />
                    </svg>
                    {{ t('onair.previous') }}
                </button>
                <button
                    v-if="playlistStore.playoutIsRunning"
                    class="transport-btn bg-ok-soft! text-ok! border-ok/50! font-semibold"
                    aria-pressed="true"
                    :disabled="locked || !!busy"
                    @click="processCommand('start')"
                >
                    <svg width="18" height="18" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
                        <path d="M4.5 2.5v11l9-5.5z" />
                    </svg>
                    {{ t('onair.running') }}
                </button>
                <button
                    v-else
                    class="transport-btn font-semibold"
                    :disabled="locked || !!busy"
                    @click="processCommand('start')"
                >
                    <svg width="18" height="18" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
                        <path d="M4.5 2.5v11l9-5.5z" />
                    </svg>
                    {{ t('onair.start') }}
                </button>
                <button
                    class="transport-btn"
                    :disabled="locked || !!busy || !playlistStore.playoutIsRunning"
                    @click="processCommand('stop')"
                >
                    <svg
                        width="18"
                        height="18"
                        viewBox="0 0 16 16"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.5"
                        aria-hidden="true"
                    >
                        <rect x="3.5" y="3.5" width="9" height="9" rx="1.5" />
                    </svg>
                    {{ t('onair.stop') }}
                </button>
                <button class="transport-btn" :disabled="locked || !!busy" @click="processCommand('restart')">
                    <svg
                        width="18"
                        height="18"
                        viewBox="0 0 16 16"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.5"
                        aria-hidden="true"
                    >
                        <path d="M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3h-3" />
                    </svg>
                    {{ t('onair.restart') }}
                </button>
                <button
                    class="transport-btn"
                    :disabled="navigationBlocked || !!busy"
                    :title="t('onair.syncHint')"
                    @click="playoutCommand('reset')"
                >
                    <svg
                        width="18"
                        height="18"
                        viewBox="0 0 16 16"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.5"
                        aria-hidden="true"
                    >
                        <path
                            d="M2.5 8a5.5 5.5 0 0 1 9.5-3.8M13.5 8a5.5 5.5 0 0 1-9.5 3.8M12 1.8v2.6H9.4M4 14.2v-2.6h2.6"
                        />
                    </svg>
                    {{ t('onair.resync') }}
                </button>
                <button class="transport-btn" :disabled="navigationBlocked || !!busy" @click="playoutCommand('next')">
                    {{ t('onair.next') }}
                    <svg
                        width="18"
                        height="18"
                        viewBox="0 0 16 16"
                        fill="none"
                        stroke="currentColor"
                        stroke-width="1.5"
                        aria-hidden="true"
                    >
                        <path d="M12.5 3v10M3.5 3.5 10 8l-6.5 4.5z" />
                    </svg>
                </button>
            </div>
            <div v-if="locked" class="absolute inset-0 flex items-center justify-center">
                <button
                    type="button"
                    class="inline-flex items-center gap-2 min-h-10 px-4 rounded-full border border-line-strong bg-base-100/90 text-[13px] font-semibold cursor-pointer shadow-glow hover:bg-raised"
                    data-testid="transport-unlock"
                    :aria-label="`${t('onair.locked')}. ${t('onair.unlockControls')}`"
                    :title="t('onair.unlockControls')"
                    @click="locked = false"
                >
                    <i class="bi bi-lock-fill" aria-hidden="true" />
                    {{ t('onair.locked') }}
                </button>
            </div>
        </div>
        <button
            v-if="!props.stacked && !locked"
            type="button"
            class="btn-icon min-h-11 min-w-11"
            :aria-label="t('onair.lockControls')"
            :title="t('onair.lockControlsHint')"
            @click="locked = true"
        >
            <i class="bi bi-unlock" aria-hidden="true" />
        </button>
    </section>
</template>
<style scoped>
@reference '@/assets/css/main.css';

.transport-btn {
    @apply inline-flex items-center gap-2.5 min-h-13 px-4 rounded-[10px] bg-raised text-base-content border border-line-strong cursor-pointer;
}

.transport-btn:hover:not(:disabled) {
    @apply bg-base-300;
}

.transport-btn:disabled {
    @apply opacity-45 cursor-not-allowed;
}

/* In a column: icon over label, as tall as the window allows. */
.stacked .transport-btn {
    @apply flex-col justify-center gap-1 px-1.5 text-[13px] text-center;
    min-height: clamp(48px, 7vh, 72px);
}

@media (max-height: 820px) {
    .stacked .transport-btn {
        min-height: 44px;
    }
}
</style>
