<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useDebounceFn } from '@vueuse/core'
import { useHead } from '@unhead/vue'

import AddProgramDialog from '@/components/player/AddProgramDialog.vue'
import LibraryPanel from '@/components/player/LibraryPanel.vue'
import GraphicsQuickBar from '@/components/player/GraphicsQuickBar.vue'
import LivePreview from '@/components/player/LivePreview.vue'
import NowPanel from '@/components/player/NowPanel.vue'
import PlaylistGenerator from '@/components/player/PlaylistGenerator.vue'
import PlaylistLocked from '@/components/player/PlaylistLocked.vue'
import PlaylistPanel from '@/components/player/PlaylistPanel.vue'
import ProgramPreview from '@/components/player/ProgramPreview.vue'
import TransportBar from '@/components/player/TransportBar.vue'
import GenericModal from '@/components/utils/GenericModal.vue'
import PanelResizer from '@/components/utils/PanelResizer.vue'
import VideoPlayer from '@/components/utils/VideoPlayer.vue'

import { createFilePreviewUrl } from '@/composables/fileAccess'
import { usePanelWidth } from '@/composables/panelWidth'
import { stringFormatter } from '@/composables/helper'
import { fileName, isRemoteSource, type AddPlace, type LibraryFile } from '@/composables/player'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { usePlaylist } from '@/stores/playlist'
import { useProgrammes } from '@/stores/programmes'
import { useSchedule } from '@/stores/schedule'

const { t } = useI18n()
const { mediaType } = stringFormatter()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()
const playlistStore = usePlaylist()
const programmes = useProgrammes()
const scheduleStore = useSchedule()

const playlistPanel = ref<InstanceType<typeof PlaylistPanel>>()
/** The library's width, dragged by its edge; the playlist keeps 640 px beside it. */
const {
    width: libraryWidth,
    set: setLibraryWidth,
    reset: resetLibraryWidth,
    reserve: libraryReserve,
    panelClass: libraryClass,
    panelStyle: libraryStyle,
} = usePanelWidth('player-library-width', 656)
const showGenerator = ref(false)
/** A program folder being added, from the library (+) or dropped at an index. */
const program = ref<{ folder: string; dropIndex: number | null } | null>(null)
const preview = ref<{
    name: string
    url: string
    options: Record<string, unknown> | null
    /** An assembled program, watched clip by clip. */
    program?: string
} | null>(null)

let statusTimer: ReturnType<typeof setInterval> | undefined
let dayTimer: ReturnType<typeof setInterval> | undefined

useHead({
    title: computed(() => t('nav.player')),
})

const playlistMode = computed(() => configStore.playout.processing?.mode !== 'folder')

/**
 * The Player shows the air (the video, the clock and the transport) with the
 * day's playlist and the library under it, where the playlist is built, so
 * what comes next is seen and changed without leaving it. In folder mode
 * there is no playlist: the library and a note take its place.
 */
const withList = playlistMode
/** An operator without the Playlist area sees the lists frosted and locked. */
const canEditList = computed(() => authStore.canUse('playlist'))
/** And one without the Player area, the controls. */
const canControl = computed(() => authStore.canUse('player'))
const listShown = computed(() => !playlistMode.value || canEditList.value)

// The guide lookup runs a moment after the last change, not on every keystroke.
const refreshProgrammes = useDebounceFn(() => programmes.refresh(), 400)

watch(() => playlistStore.playlist, refreshProgrammes, { deep: true, immediate: true })

async function loadStatus() {
    try {
        await scheduleStore.loadStatus()
    } catch {
        // The panels stay quiet when the scheduler cannot be reached.
    }
}

async function loadDay() {
    try {
        await scheduleStore.loadDay(playlistStore.listDate)
    } catch {
        // Lives and events are extra information on the player.
    }
}

onMounted(() => {
    loadStatus()
    loadDay()
    scheduleStore.loadLives().catch(() => undefined)
    statusTimer = setInterval(loadStatus, 3000)
    dayTimer = setInterval(loadDay, 60000)
})

onBeforeUnmount(() => {
    clearInterval(statusTimer)
    clearInterval(dayTimer)
})

watch(() => [playlistStore.listDate, configStore.i], loadDay)

function addFile(file: LibraryFile) {
    playlistPanel.value?.addFile(file)
}

function addProgram(files: LibraryFile[], place: AddPlace, label: string) {
    playlistPanel.value?.addFiles(files, place, label)
    program.value = null
}

function openGenerator() {
    showGenerator.value = true
}

/** Path for the file access token: relative to the folder above the storage root. */
function accessPath(source: string): string {
    const storage = configStore.channels[configStore.i]?.storage ?? ''
    const parent = storage.slice(0, storage.lastIndexOf('/'))

    return parent && source.startsWith(parent) ? source.slice(parent.length) : source
}

async function openPreview(source: string) {
    const name = fileName(source)
    let url = source

    if (/\.program$/i.test(source)) {
        preview.value = { name, url: '', options: null, program: source }

        return
    }

    if (!isRemoteSource(source)) {
        try {
            url = await createFilePreviewUrl(configStore.channels[configStore.i]?.id, accessPath(source))
        } catch (error) {
            indexStore.msgAlert('error', error instanceof Error ? error.message : String(error), 5)
            return
        }
    }

    const kind = mediaType(name)
    const extension = name.split('.').pop()?.toLowerCase() ?? ''
    const type =
        kind === 'audio'
            ? `audio/${extension}`
            : kind === 'live' || url.includes('.m3u8')
              ? 'application/x-mpegURL'
              : `video/${extension === 'mov' ? 'mp4' : extension}`

    preview.value = {
        name,
        url,
        options:
            kind === 'image'
                ? null
                : {
                      liveui: false,
                      controls: true,
                      suppressNotSupportedError: true,
                      autoplay: true,
                      preload: 'auto',
                      sources: [{ type, src: url }],
                  },
    }
}
</script>
<template>
    <div
        class="mx-auto px-4 sm:px-6 flex flex-col"
        :class="withList ? 'player-page max-w-[1920px] pt-4 pb-4 gap-3' : 'max-w-[1440px] pt-5 gap-4 pb-8'"
    >
        <template v-if="withList">
            <h1 class="sr-only">{{ t('nav.player') }}</h1>
            <div class="player-air">
                <LivePreview class="player-preview" fit />
                <NowPanel class="player-now" fit />
                <TransportBar class="player-side" stacked :allowed="canControl" />
            </div>
        </template>
        <template v-else>
            <div class="flex flex-wrap gap-4">
                <div class="flex-[999_1_640px] min-w-0 flex flex-col gap-3">
                    <LivePreview />
                    <GraphicsQuickBar />
                </div>
                <NowPanel class="flex-[1_1_380px] min-w-0" />
            </div>

            <TransportBar :allowed="canControl" />
        </template>

        <!--
            The air with the day's playlist under it. The editor stays mounted
            while hidden (an operator without the Playlist area), since the
            clock and "up next" read the list it loads.
        -->
        <div v-show="listShown" class="flex flex-wrap gap-4 items-start" :class="{ 'player-lists': withList }">
            <LibraryPanel
                v-if="!withList || canEditList"
                id="player-library"
                class="flex-[1_1_280px] w-full lg:max-w-[340px] max-h-[70vh]"
                :class="[
                    withList ? 'player-library' : 'lg:sticky lg:top-[72px] lg:max-h-[calc(100vh-96px)]',
                    libraryClass,
                ]"
                :style="libraryStyle"
                :allow-add="playlistMode"
                @preview="openPreview"
                @add="addFile"
                @add-program="(folder) => (program = { folder, dropIndex: null })"
            />
            <PanelResizer
                v-if="!withList || canEditList"
                :width="libraryWidth"
                :reserve="libraryReserve"
                :label="t('onair.resizeLibrary')"
                :hint="t('onair.resizeLibraryHint')"
                controls="player-library"
                @resize="setLibraryWidth"
                @reset="resetLibraryWidth"
            />
            <PlaylistPanel
                v-if="playlistMode"
                ref="playlistPanel"
                class="flex-[999_1_640px]"
                :class="{ 'player-playlist': withList }"
                :active="canEditList"
                fill
                @preview="openPreview"
                @generate="openGenerator"
                @add-program="(folder, index) => (program = { folder, dropIndex: index })"
            />
            <section v-else class="card-box flex-[999_1_640px] p-6 flex flex-col gap-2">
                <h2 class="m-0 text-[15px] font-semibold">{{ t('onair.folderModeTitle') }}</h2>
                <p class="m-0 text-muted">{{ t('onair.folderModeText') }}</p>
                <RouterLink
                    :to="{
                        path: '/configure/programming',
                        query: { channel: configStore.channels[configStore.i]?.id },
                    }"
                    class="link-accent self-start"
                >
                    {{ t('onair.folderModeLink') }}
                </RouterLink>
            </section>
        </div>

        <PlaylistLocked v-if="withList && !canEditList" class="player-lists" />

        <GenericModal
            :show="preview !== null"
            :title="preview ? `${t('onair.preview')}: ${preview.name}` : ''"
            hide-buttons
            :modal-action="() => (preview = null)"
        >
            <ProgramPreview
                v-if="preview?.program"
                :channel-id="configStore.channels[configStore.i]?.id"
                :source="preview.program"
            />
            <div v-else-if="preview" class="w-5xl max-w-full aspect-video bg-black rounded-field overflow-hidden">
                <VideoPlayer v-if="preview.options" reference="previewPlayer" :options="preview.options" />
                <img v-else :src="preview.url" class="w-full h-full object-contain" :alt="preview.name" />
            </div>
        </GenericModal>

        <PlaylistGenerator v-if="showGenerator" :close="() => (showGenerator = false)" />
        <AddProgramDialog
            v-if="program"
            :folder="program.folder"
            :drop-index="program.dropIndex"
            @close="program = null"
            @add="addProgram"
        />
    </div>
</template>

<style scoped>
/*
 * The Player with its playlist. On a narrow or low window the page scrolls,
 * the cards stack and the lists keep a height of their own. From 1200 x 640
 * the page fits the window and never scrolls: the three cards of the air are
 * as tall as the player's card, whose picture is 16:9, and the library and
 * the playlist take the rest and scroll inside, each under the mouse. The
 * playlist comes first: the air takes 20% of the height and 40 px (240 to
 * 300 px), the day map loses its hours under 900 px, and the playlist's
 * header keeps to one line: under 1900 px wide it drops the day's total, its
 * visible title and Open all and Close all, which the More menu also has.
 */
.player-air {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
}

.player-preview {
    flex: 999 1 560px;
    min-width: 0;
}

.player-now {
    flex: 1 1 360px;
    min-width: 0;
}

.player-side {
    flex: 1 1 280px;
    min-width: 0;
}

.player-playlist {
    height: 75vh;
    min-height: 420px;
}

@media (min-width: 1200px) and (min-height: 640px) {
    .player-page {
        height: calc(100dvh - 57px);
        overflow: hidden;
        --air: clamp(240px, calc(20vh + 40px), 300px);
    }

    .player-air {
        display: grid;
        grid-template-columns: auto minmax(0, 1fr) clamp(270px, 20vw, 340px);
        height: var(--air);
        flex: none;
    }

    /* The card: 1 px border and 10 px padding around the picture, 28 px for the status line. */
    .player-preview {
        width: calc((var(--air) - 50px) * 16 / 9 + 22px);
    }

    .player-now,
    .player-side {
        min-height: 0;
    }

    .player-side {
        overflow-y: auto;
        overscroll-behavior: contain;
    }

    .player-lists {
        flex: 1 1 0;
        min-height: 0;
        flex-wrap: nowrap;
        align-items: stretch;
    }

    .player-library {
        flex: 0 0 clamp(260px, 18vw, 340px);
        max-height: 100%;
        align-self: flex-start;
    }

    /* The width dragged by the library's edge (see .panel-sized). */
    .player-library.panel-sized {
        flex-basis: clamp(240px, var(--panel-width), calc(100% - var(--panel-reserve)));
    }

    .player-playlist {
        height: auto;
        min-height: 0;
    }
}

@media (min-width: 1200px) and (max-height: 899px) {
    .player-playlist :deep(.day-map) {
        padding-block: 8px;
    }

    .player-playlist :deep(.day-map-bar) {
        height: 22px;
    }

    .player-playlist :deep(.day-map-hours) {
        display: none;
    }
}

@media (max-width: 1899px) {
    .player-playlist :deep(.day-total),
    .player-playlist :deep(.expand-all) {
        display: none;
    }

    /* The card is the playlist: its title stays for screen readers only. */
    .player-playlist :deep(.playlist-title) {
        position: absolute;
        width: 1px;
        height: 1px;
        overflow: hidden;
        clip-path: inset(50%);
        white-space: nowrap;
    }
}
</style>
