<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import { uptimeLabel } from '@/composables/player'
import { useConfig } from '@/stores/config'
import { usePlaylist } from '@/stores/playlist'

/**
 * The line under the preview: whether the playout runs and for how long, how
 * each output reaches its destination, and the channel's XMLTV guide.
 */
/**
 * `oneLine`: under a picture sized to fit, the line does not wrap: the status
 * scrolls sideways, shows whole under the mouse, and the guide link stays in
 * view at its end.
 */
withDefaults(defineProps<{ oneLine?: boolean }>(), { oneLine: false })

const { t } = useI18n()
const configStore = useConfig()
const playlistStore = usePlaylist()

const channel = computed(() => configStore.channels[configStore.i])

/** On air, failing or stopped, as the line's first item says it. */
const stateLabel = computed(() => {
    if (playlistStore.playoutIsRunning && playlistStore.failure) {
        return t('onair.failing', {
            error: playlistStore.failure.message,
            seconds: playlistStore.failure.retry_in,
            attempts: playlistStore.failure.attempts,
        })
    }

    if (playlistStore.playoutIsRunning) {
        return playlistStore.uptime !== null
            ? t('onair.runningFor', { time: uptimeLabel(playlistStore.uptime) })
            : t('onair.running')
    }

    return t('onair.notRunning')
})

/** Whether a network output reaches its receiver; empty for HLS and desktop. */
const outputLinkLabel = computed(() => {
    const link = playlistStore.outputLink

    if (!playlistStore.playoutIsRunning || playlistStore.failure || !link || link.state === 'idle') {
        return ''
    }

    const destination = link.destination ?? ''

    switch (link.state) {
        case 'connecting':
            return t('onair.outputConnecting', { destination })
        case 'listening':
            return t('onair.outputListening', { destination })
        case 'connected':
            return t('onair.outputConnected', { destination })
        default:
            return t('onair.outputRetrying', { destination, error: link.error ?? '' })
    }
})

/** Each extra output on air, and how it reaches its destination. */
const extraOutputs = computed(() =>
    !playlistStore.playoutIsRunning || playlistStore.failure
        ? []
        : playlistStore.extraOutputs
              .filter((extra) => extra.state !== 'idle')
              .map((extra) => {
                  const destination = extra.destination ?? ''
                  const status =
                      extra.state === 'connecting'
                          ? t('onair.extraConnecting', { destination })
                          : extra.state === 'listening'
                            ? t('onair.extraListening', { destination })
                            : extra.state === 'connected'
                              ? t('onair.extraConnected', { destination })
                              : t('onair.extraRetrying', { error: extra.error ?? '' })

                  return {
                      id: extra.id,
                      state: extra.state,
                      text: t('onair.extraOutput', { label: extra.label, status }),
                  }
              }),
)

const xmltvUrl = computed(() => (channel.value ? `/xmltv/${channel.value.id}/guide.xml` : ''))

/** The one-line status is wider than its room: the mouse over it shows it whole. */
const cutOff = ref(false)
const wholeStatus = computed(() =>
    cutOff.value
        ? [stateLabel.value, outputLinkLabel.value, ...extraOutputs.value.map((extra) => extra.text)]
              .filter(Boolean)
              .join(' · ')
        : undefined,
)

function measure(event: MouseEvent) {
    const line = event.currentTarget as HTMLElement

    cutOff.value = line.scrollWidth > line.clientWidth
}
</script>
<template>
    <div class="flex gap-x-4.5 gap-y-2 text-muted text-[13px]" :class="oneLine ? 'h-5 items-center' : 'flex-wrap'">
        <div
            class="gap-x-4.5"
            :class="
                oneLine
                    ? 'flex min-w-0 items-center overflow-x-auto whitespace-nowrap [scrollbar-width:none]'
                    : 'contents'
            "
            :title="oneLine ? wholeStatus : undefined"
            @mouseenter="measure"
        >
            <span
                v-if="playlistStore.playoutIsRunning && playlistStore.failure"
                class="inline-flex items-center gap-1.5 text-on-air-text font-medium"
                role="alert"
            >
                <span class="dot bg-on-air" aria-hidden="true" />
                {{ stateLabel }}
            </span>
            <span v-else-if="playlistStore.playoutIsRunning" class="inline-flex items-center gap-1.5">
                <span class="dot bg-ok" aria-hidden="true" />
                {{ stateLabel }}
            </span>
            <span v-else class="inline-flex items-center gap-1.5">
                <span class="dot bg-subtle" aria-hidden="true" />{{ stateLabel }}
            </span>
            <span
                v-if="outputLinkLabel"
                class="inline-flex items-center gap-1.5"
                :class="playlistStore.outputLink?.state === 'retrying' ? 'text-on-air-text' : ''"
                role="status"
            >
                <span
                    class="dot"
                    :class="
                        playlistStore.outputLink?.state === 'connected'
                            ? 'bg-ok'
                            : playlistStore.outputLink?.state === 'retrying'
                              ? 'bg-on-air'
                              : 'bg-subtle'
                    "
                    aria-hidden="true"
                />
                {{ outputLinkLabel }}
            </span>
            <span
                v-for="extra in extraOutputs"
                :key="extra.id"
                class="inline-flex items-center gap-1.5"
                :class="extra.state === 'retrying' ? 'text-on-air-text' : ''"
                role="status"
            >
                <span
                    class="dot"
                    :class="
                        extra.state === 'connected' ? 'bg-ok' : extra.state === 'retrying' ? 'bg-on-air' : 'bg-subtle'
                    "
                    aria-hidden="true"
                />
                {{ extra.text }}
            </span>
        </div>
        <a
            v-if="xmltvUrl"
            :href="xmltvUrl"
            target="_blank"
            rel="noopener"
            class="link-accent shrink-0 whitespace-nowrap"
        >
            {{ t('onair.xmltvLink') }}
        </a>
    </div>
</template>
