<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import { authFetch } from '@/composables/authFetch'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { usePlaylist } from '@/stores/playlist'

/**
 * `stacked`: a narrow column (the Player with its playlist): the buttons as
 * keys in two rows, back, play and next above, stop, restart and sync under.
 * `allowed`: false for an operator without the Player area, who sees the
 * controls frosted under a padlock that does not open.
 */
const props = withDefaults(defineProps<{ stacked?: boolean; allowed?: boolean }>(), {
    stacked: false,
    allowed: true,
})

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

/** Locked by the operator, or out of their areas. */
const blocked = computed(() => locked.value || !props.allowed)
const navigationBlocked = computed(() => blocked.value || !playlistStore.playoutIsRunning)

function channelId() {
    return configStore.channels[configStore.i]?.id
}

async function processCommand(command: 'start' | 'stop' | 'restart') {
    if (blocked.value) {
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
    if (blocked.value) {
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
                v-if="!blocked"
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
                    props.stacked ? 'keys grid grid-cols-3 h-full' : 'flex flex-wrap',
                    { 'blur-[3px] opacity-60 select-none': blocked },
                ]"
                :inert="blocked"
                :aria-hidden="blocked ? 'true' : undefined"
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
                    :disabled="blocked || !!busy"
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
                    :disabled="blocked || !!busy"
                    @click="processCommand('start')"
                >
                    <svg width="18" height="18" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
                        <path d="M4.5 2.5v11l9-5.5z" />
                    </svg>
                    {{ t('onair.start') }}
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
                <button
                    class="transport-btn"
                    :disabled="blocked || !!busy || !playlistStore.playoutIsRunning"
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
                <button class="transport-btn" :disabled="blocked || !!busy" @click="processCommand('restart')">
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
            </div>
            <div v-if="blocked" class="absolute inset-0 flex items-center justify-center">
                <span
                    v-if="!props.allowed"
                    class="inline-flex items-center gap-2 min-h-10 px-4 rounded-full border border-line-strong bg-base-100/90 text-[13px] font-semibold"
                    data-testid="transport-no-access"
                    :title="t('onair.controlsNoAccessText')"
                >
                    <i class="bi bi-lock-fill" aria-hidden="true" />
                    {{ t('onair.controlsNoAccess') }}
                </span>
                <button
                    v-else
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
            v-if="!props.stacked && !blocked"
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

/*
 * Stacked: keys, icon over label, filling the card. The first row (back,
 * play, next) is taller and its icons larger than the second (stop,
 * restart, sync), so stop sits away from play.
 */
.keys {
    grid-template-rows: minmax(64px, 1.35fr) minmax(48px, 1fr);
}

.stacked .transport-btn {
    @apply flex-col justify-center gap-1.5 min-h-0 px-1 text-[13px] font-medium leading-tight text-center;
}

.stacked .transport-btn svg {
    order: -1;
    width: 22px;
    height: 22px;
}

.stacked .transport-btn:nth-child(n + 4) {
    @apply gap-1 text-[12px];
}

.stacked .transport-btn:nth-child(n + 4) svg {
    width: 17px;
    height: 17px;
}
</style>
