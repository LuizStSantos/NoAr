<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useHead } from '@unhead/vue'
import { useRoute, useRouter } from 'vue-router'
import dayjs from 'dayjs'

import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import { useMedia } from '@/stores/media'
import { useSchedule } from '@/stores/schedule'
import { useUploads } from '@/stores/uploads'

import CommercialCard from '@/components/storage/CommercialCard.vue'
import FolderTree from '@/components/storage/FolderTree.vue'
import FolderBadge from '@/components/storage/FolderBadge.vue'
import ImageViewer from '@/components/storage/ImageViewer.vue'
import LiveCard from '@/components/storage/LiveCard.vue'
import LogoMarksEditor from '@/components/storage/LogoMarksEditor.vue'
import LiveEditor from '@/components/storage/LiveEditor.vue'
import LiveSignalPreview from '@/components/storage/LiveSignalPreview.vue'
import ProgramEditor from '@/components/storage/ProgramEditor.vue'
import ProgramPreview from '@/components/player/ProgramPreview.vue'
import SheetCard from '@/components/storage/SheetCard.vue'
import SheetEditor from '@/components/storage/SheetEditor.vue'
import StorageFileDialogs from '@/components/storage/StorageFileDialogs.vue'
import StorageImageGrid from '@/components/storage/StorageImageGrid.vue'
import GenericModal from '@/components/utils/GenericModal.vue'
import VideoPlayer from '@/components/utils/VideoPlayer.vue'

import { authFetch } from '@/composables/authFetch'
import { type Conversion, useConversions } from '@/composables/conversions'
import { createFilePreviewUrl } from '@/composables/fileAccess'
import { stringFormatter } from '@/composables/helper'
import {
    LIVES_FOLDER,
    guideEntries,
    markCommercial,
    markIdentFolder,
    readSheet,
    storageJoin,
    type GuideEntry,
    uploadArtwork,
} from '@/composables/storage'
import { useStorageFileActions, type StorageRow as Row } from '@/composables/storageFileActions'
import {
    storageImageKey as imageKey,
    useStorageImages,
    type StorageFileView as FileView,
} from '@/composables/storageImages'

const { t, locale } = useI18n()
const configStore = useConfig()
const indexStore = useIndex()
const mediaStore = useMedia()
const route = useRoute()
const router = useRouter()
const scheduleStore = useSchedule()
const { mediaType, fileSize } = stringFormatter()
const uploads = useUploads()

const DRAG_TYPE = 'application/x-noar-files'
const IMAGE_TYPES = ['jpg', 'jpeg', 'png', 'webp', 'gif']

const channelId = computed(() => configStore.channels[configStore.i]?.id ?? 0)
const authStore = useAuth()
const current = computed(() => storageJoin(mediaStore.folderTree.source))
const crumbs = computed(() => {
    const parts = current.value ? current.value.split('/') : []

    return [
        { name: t('storage.root'), path: '' },
        ...parts.map((name, index) => ({ name, path: parts.slice(0, index + 1).join('/') })),
    ]
})

const FILE_VIEWS: FileView[] = ['videos', 'images', 'all']

const view = ref<FileView>(initialView())
const filter = ref('')
const selected = ref<string[]>([])
const sheet = ref<MediaSheet | null>(null)
const editorPath = ref<string | null>(null)
/** Storage path of the video whose stretches without logo are being edited. */
const logoMarksPath = ref<string | null>(null)
const logoMarksLength = ref(0)
/** The tab the marks editor opens on. */
const logoMarksKind = ref<'trim' | 'graphics'>('graphics')
const treeVersion = ref(0)
const disk = ref<{ total: number; free: number } | null>(null)
const dropActive = ref(false)
const uploadInput = ref<HTMLInputElement>()

const {
    renameTarget,
    renameValue,
    showCreate,
    newFolderName,
    deleteNames,
    deleteRecursive,
    deleteHasFolder,
    moveNames,
    moveTarget,
    downloading,
    failed,
    move,
    startRename,
    finishRename,
    finishCreate,
    finishDelete,
    startMove,
    finishMove,
    downloadFile,
} = useStorageFileActions({ channelId, current, selected, folders: () => mediaStore.folderTree.folders, refresh })

/** `program`: an assembled program, watched clip by clip. */
const preview = ref<{ name: string; options: any; failed: boolean; program?: string; live?: string } | null>(null)

useHead({ title: computed(() => t('storage.title')) })

function readSetting(key: string): string | null {
    try {
        return localStorage.getItem(key)
    } catch {
        return null
    }
}

function writeSetting(key: string, value: string) {
    try {
        localStorage.setItem(key, value)
    } catch {
        // Only a convenience: the choice is not kept.
    }
}

function initialView(): FileView {
    const saved = readSetting('storage-view')

    if (FILE_VIEWS.includes(saved as FileView)) {
        return saved as FileView
    }

    // The earlier two-way choice.
    return readSetting('storage-all-files') === 'true' ? 'all' : 'videos'
}

const rows = computed<Row[]>(() => {
    const needle = filter.value.trim().toLowerCase()
    const folders: Row[] = mediaStore.folderTree.folders.map((folder) => ({ name: folder.name, folder: true }))
    const files: Row[] = mediaStore.folderTree.files
        .filter(
            (file) =>
                view.value === 'all' ||
                isLiveFolder.value ||
                isVideo(file) ||
                isProgram(file) ||
                // A video that cannot go on air is shown, with why, rather than left out.
                file.unreadable ||
                file.not_accepted,
        )
        .map((file) => ({ name: file.name, folder: false, file }))

    return [...folders, ...files].filter((row) => !needle || row.name.toLowerCase().includes(needle))
})

/** Playable video or audio; images can be in the channel's extensions too. */
function isVideo(file?: FileObject): boolean {
    return Boolean(file) && file?.media !== false && !file?.program && !isImage(file?.name ?? '')
}

/** An assembled program: blocks and breaks under one title. */
function isProgram(file?: FileObject): boolean {
    return Boolean(file?.program)
}

/** A live's address file: it plays its signal and has no part on air or stretches without logo to set. */
function isLive(file?: FileObject): boolean {
    return Boolean(file?.live) || extension(file?.name ?? '') === 'live'
}

/** A video whose part on air and stretches without logo can be set. */
function isMarkable(file?: FileObject): boolean {
    return isVideo(file) && !isLive(file)
}

function isImage(name: string): boolean {
    return IMAGE_TYPES.includes(extension(name))
}

const videos = computed(() => mediaStore.folderTree.files.filter((file) => isVideo(file)))
const images = computed(() => mediaStore.folderTree.files.filter((file) => isImage(file.name)))
const shownImages = computed(() => {
    const needle = filter.value.trim().toLowerCase()

    return images.value.filter((file) => !needle || file.name.toLowerCase().includes(needle))
})

const { imageUrls, imageDims, imageFailed, imageLoaded, viewerIndex, viewerImages, openViewer } = useStorageImages({
    channelId,
    current,
    view,
    images,
    shownImages,
})
const viewerBusy = ref(false)

const imagesSummary = computed(() => {
    const bytes = images.value.reduce((sum, file) => sum + (file.size ?? 0), 0)

    return t(
        'storage.images.summary',
        { count: images.value.length, size: fileSize(bytes, 1) || '0 B' },
        images.value.length,
    )
})

/** Whose artwork the open folder holds, for the image labels. */
const artworkOwner = computed<'series' | 'movie' | 'folder'>(() => {
    if (!sheet.value?.file) {
        return 'folder'
    }

    return sheet.value.kind === 'movie' ? 'movie' : 'series'
})

/** Name of the open folder's poster or wide image, when it is a file here. */
function artworkHere(path: string | null | undefined): string | null {
    if (!path) {
        return null
    }

    const parts = storageJoin(path).split('/')
    const name = parts.pop() ?? ''

    return parts.join('/') === current.value ? name : null
}

const posterHere = computed(() => artworkHere(sheet.value?.poster))
const backdropHere = computed(() => artworkHere(sheet.value?.backdrop))

/** Make an image of the folder its poster or wide image. */
async function useAsArtwork(kind: ArtworkKind, name: string) {
    const file = images.value.find((item) => item.name === name)
    const url = file ? imageUrls.get(imageKey(file)) : null

    if (!url) {
        return
    }

    viewerBusy.value = true

    try {
        const response = await fetch(url)

        if (!response.ok) {
            throw new Error(response.statusText || String(response.status))
        }

        const blob = await response.blob()

        await cardArtwork(kind, new File([blob], name, { type: blob.type }))
    } catch (e) {
        failed(e)
    } finally {
        viewerBusy.value = false
    }
}
/** How each video of the open folder shows up in the guide: title and episode. */
const guide = ref<Record<string, GuideEntry>>({})
/** The open folder's videos use a series or film sheet (its own or a parent's). */
const folderSheet = computed(() => {
    if (!sheet.value || (!sheet.value.file && !sheet.value.inherited_from)) {
        return null
    }

    return sheet.value.kind === 'movie' ? 'movie' : 'series'
})

async function loadGuide() {
    const storage = (configStore.channels[configStore.i]?.storage ?? '').replace(/\/+$/, '')
    const files = videos.value.slice(0, 300)

    if (!files.length || !storage) {
        guide.value = {}
        return
    }

    try {
        const found = await guideEntries(
            channelId.value,
            storage,
            files.map((file) => storageJoin(current.value, file.name)),
        )

        guide.value = Object.fromEntries(files.map((file, index) => [file.name, found[index]]))
    } catch {
        guide.value = {}
    }
}
const summary = computed(() => {
    const seconds = videos.value.reduce((sum, file) => sum + (file.duration || 0), 0)

    return t('storage.summary', { count: videos.value.length, length: clock(seconds) }, videos.value.length)
})
const allSelected = computed(
    () => rows.value.length > 0 && rows.value.every((row) => selected.value.includes(row.name)),
)
const sheetFolders = computed(() => mediaStore.folderTree.sheet_folders ?? [])
const liveFolders = computed(() => mediaStore.folderTree.live_folders ?? [])
const commercialFolders = computed(() => mediaStore.folderTree.commercial_folders ?? [])
/** The commercials folder the open folder lies in (itself or a parent). */
const commercialOf = computed(() => (current.value ? (mediaStore.folderTree.commercial ?? null) : null))
const commercialBusy = ref(false)
const identFolders = computed(() => mediaStore.folderTree.ident_folders ?? [])
/** The idents folder the open folder lies in (itself or a parent). */
const identOf = computed(() => (current.value ? (mediaStore.folderTree.ident ?? null) : null))

async function setCommercial(path: string, commercial: boolean) {
    commercialBusy.value = true

    try {
        await markCommercial(channelId.value, path, commercial)
        indexStore.msgAlert(
            'success',
            commercial ? t('storage.commercial.marked') : t('storage.commercial.unmarked'),
            2,
        )
        treeVersion.value++
        await refresh()
    } catch (e) {
        failed(e)
    } finally {
        commercialBusy.value = false
    }
}

async function setIdentFolder(path: string, ident: boolean) {
    commercialBusy.value = true

    try {
        await markIdentFolder(channelId.value, path, ident)
        indexStore.msgAlert('success', ident ? t('storage.ident.marked') : t('storage.ident.unmarked'), 2)
        treeVersion.value++
        await refresh()
    } catch (e) {
        failed(e)
    } finally {
        commercialBusy.value = false
    }
}

// A live's folder: its address file, the live as the Scheduler knows it, and
// the last signal test.
const liveFile = computed(() => mediaStore.folderTree.files.find((file) => extension(file.name) === 'live'))
const isLiveFolder = computed(() => Boolean(current.value && liveFile.value))
const currentLive = computed(() => {
    const file = liveFile.value

    if (!file) {
        return null
    }

    const path = storageJoin(current.value, file.name)

    return scheduleStore.lives.find((live) => live.path === path) ?? null
})
const liveEditor = ref<{ live: LiveSource | null } | null>(null)
/** The assembled program being made (`path` null) or changed. */
const programEditor = ref<{ path: string | null } | null>(null)
const liveTests = reactive(new Map<string, { ok: boolean; text: string; at: string }>())
const liveTesting = ref(false)

const liveNext = computed(() => {
    const path = currentLive.value?.path

    if (!path) {
        return ''
    }

    const active = scheduleStore.status.active

    if (active?.kind === 'live' && active.item === path) {
        return t('storage.live.onAirNow')
    }

    const next = scheduleStore.status.next.find(
        (occurrence) => occurrence.event.kind === 'live' && occurrence.event.sources.includes(path),
    )

    if (!next) {
        return t('storage.live.noSchedule')
    }

    return t('storage.live.nextAt', {
        day:
            next.start.slice(0, 10) === dayjs().format('YYYY-MM-DD')
                ? t('storage.live.today')
                : t('storage.live.tomorrow'),
        start: next.start.slice(11, 16),
        end: next.end.slice(11, 16),
    })
})

async function loadLiveInfo() {
    await Promise.all([
        scheduleStore.loadLives().catch(() => undefined),
        scheduleStore.loadStatus().catch(() => undefined),
    ])
}

async function testLive() {
    const live = currentLive.value

    if (!live) {
        return
    }

    liveTesting.value = true

    try {
        const result = await scheduleStore.testSignal(live.url)

        liveTests.set(live.path, { ok: result.ok, text: result.error ?? '', at: dayjs().format('HH:mm') })
    } catch (e) {
        liveTests.set(live.path, {
            ok: false,
            text: e instanceof Error ? e.message : String(e),
            at: dayjs().format('HH:mm'),
        })
    } finally {
        liveTesting.value = false
    }
}

function scheduleLive(path?: string) {
    if (path) {
        router.push({ path: '/schedule', query: { live: path } })
    }
}

async function liveSaved(live: LiveSource, schedule: boolean) {
    liveEditor.value = null
    await loadLiveInfo()

    if (schedule) {
        scheduleLive(live.path)
        return
    }

    const folder = live.path.split('/').slice(0, -1).join('/')

    treeVersion.value++

    if (folder === current.value) {
        await refresh()
    } else {
        await load(folder)
    }
}

/** What each file of a live's folder is for. */
function liveRole(name: string): string {
    const lower = name.toLowerCase()

    if (extension(lower) === 'live') {
        return t('storage.live.fileAddress')
    }

    if (lower === 'tvshow.nfo') {
        return t('storage.live.fileGuide')
    }

    if (isImage(lower) && lower.startsWith('poster')) {
        return t('storage.live.filePoster')
    }

    if (isImage(lower) && /^(fanart|backdrop|background|landscape)/.test(lower)) {
        return t('storage.live.fileBackdrop')
    }

    return ''
}
const movieFolders = computed(() => mediaStore.folderTree.movie_folders ?? [])

function clock(seconds: number): string {
    const total = Math.round(seconds)
    const hours = Math.floor(total / 3600)
    const minutes = Math.floor((total % 3600) / 60)
    const rest = String(total % 60).padStart(2, '0')

    return hours ? `${hours}:${String(minutes).padStart(2, '0')}:${rest}` : `${minutes}:${rest}`
}

function modifiedLabel(file?: FileObject): string {
    if (!file?.modified) {
        return '—'
    }

    return dayjs.unix(file.modified).locale(locale.value.toLowerCase()).format('D MMM YYYY, HH:mm')
}

function extension(name: string): string {
    return name.split('.').pop()?.toLowerCase() ?? ''
}

function fileIcon(row: Row): string {
    if (row.folder) {
        return 'bi-folder'
    }

    const ext = extension(row.name)

    if (ext === 'nfo') {
        return 'bi-file-earmark-text'
    }

    if (ext === 'live') {
        return 'bi-broadcast'
    }

    if (IMAGE_TYPES.includes(ext)) {
        return 'bi-file-earmark-image'
    }

    return mediaType(row.name) === 'audio' ? 'bi-music-note-beamed' : 'bi-film'
}

function canPreview(row: Row): boolean {
    return !row.folder && (row.file?.media !== false || IMAGE_TYPES.includes(extension(row.name)))
}

async function load(path: string) {
    selected.value = []
    filter.value = ''
    await mediaStore.getTree(`/${path}`, false, true)
}

// Uploaded videos converting to the output format; the folder reloads as
// each one ends, for its new size or name.
const conversions = useConversions(channelId, () => refresh())

function conversionOf(name: string): Conversion | undefined {
    return conversions.byPath.value.get(storageJoin(current.value, name).replace(/^\/+/, ''))
}

function conversionLabel(conversion: Conversion): string {
    if (conversion.state === 'converting') {
        return t('storage.conversion.converting', { percent: Math.round(conversion.progress * 100) })
    }

    return t(`storage.conversion.${conversion.state}`)
}

// A queued file reached the folder on screen (or the folder of its sheet).
watch(
    () => uploads.landed,
    (landed) => {
        if (landed && landed.channelId === channelId.value) {
            conversions.poll()
        }

        if (landed && landed.channelId === channelId.value && landed.folder === current.value) {
            refresh()
        }
    },
)

async function refresh() {
    await mediaStore.getTree(`/${current.value}`, false, true)
    selected.value = selected.value.filter((name) => rows.value.some((row) => row.name === name))
    treeVersion.value++
    await loadSheet()
}

async function loadSheet() {
    const path = current.value

    if (!path || !channelId.value) {
        sheet.value = null
        return
    }

    try {
        const next = await readSheet(channelId.value, path)

        if (path === current.value) {
            sheet.value = next
        }
    } catch {
        sheet.value = null
    }
}

async function loadDisk() {
    if (!channelId.value) {
        return
    }

    try {
        const stat = await authFetch<{ storage?: { total: number; free: number } }>(`/api/system/${channelId.value}`)

        disk.value = stat.storage?.total ? stat.storage : null
    } catch {
        disk.value = null
    }
}

onMounted(async () => {
    conversions.poll()
    // Other pages link to a folder with `?path=` (the log, for example).
    const linked = typeof route.query.path === 'string' ? storageJoin(route.query.path) : null

    await load(linked ?? current.value)
    loadDisk()
})

// A link to a folder while the page is open (the uploads panel, for example).
watch(
    () => route.query.path,
    (path) => {
        if (typeof path === 'string' && storageJoin(path) !== current.value) {
            load(storageJoin(path))
        }
    },
)

watch(current, loadSheet, { immediate: true })
watch(isLiveFolder, (live) => live && loadLiveInfo(), { immediate: true })
watch(
    () => [mediaStore.folderTree.files, sheet.value],
    () => loadGuide(),
)

watch(channelId, async () => {
    await load('')
    loadDisk()
})

watch(view, (value) => {
    writeSetting('storage-view', value)
    selected.value = []
})

function toggle(name: string) {
    selected.value = selected.value.includes(name)
        ? selected.value.filter((item) => item !== name)
        : [...selected.value, name]
}

function toggleAll() {
    selected.value = allSelected.value ? [] : rows.value.map((row) => row.name)
}

// Moving with drag and drop: rows go onto the tree, folder rows or the path.
function dragRow(event: DragEvent, row: Row) {
    const names = selected.value.includes(row.name) ? selected.value : [row.name]

    event.dataTransfer?.setData(DRAG_TYPE, JSON.stringify(names))
    event.dataTransfer?.setData('text/plain', names.join('\n'))

    if (event.dataTransfer) {
        event.dataTransfer.effectAllowed = 'move'
    }
}

function droppedNames(event: DragEvent): string[] {
    try {
        return JSON.parse(event.dataTransfer?.getData(DRAG_TYPE) || '[]')
    } catch {
        return []
    }
}

function dropOnFolder(target: string, event: DragEvent) {
    const files = Array.from(event.dataTransfer?.files ?? [])

    if (files.length) {
        // Files from the computer go straight into that folder.
        dropActive.value = false
        upload(files, target)
        return
    }

    const names = droppedNames(event)

    if (names.length) {
        move(names, target)
    }
}

/** A drop on a folder row goes into that folder, not the open one. */
function dropOnRow(row: Row, event: DragEvent) {
    if (!row.folder) {
        return
    }

    event.stopPropagation()
    dropOnFolder(storageJoin(current.value, row.name), event)
}

function allowFolderDrop(event: DragEvent) {
    const types = event.dataTransfer?.types ?? []

    if (types.includes(DRAG_TYPE) || types.includes('Files')) {
        event.preventDefault()
    }
}

// Uploads: the button, or files dragged from the computer onto the list.
function onDragOverFiles(event: DragEvent) {
    if (event.dataTransfer?.types.includes('Files')) {
        event.preventDefault()
        dropActive.value = true
    }
}

function onDropFiles(event: DragEvent) {
    dropActive.value = false

    const files = Array.from(event.dataTransfer?.files ?? [])

    if (files.length) {
        upload(files)
    }
}

function onPickFiles(event: Event) {
    const input = event.target as HTMLInputElement

    upload(Array.from(input.files ?? []))
    input.value = ''
}

/** Queue files for a folder (the open one by default); they upload in the
 * background while the page is used, or left. */
function upload(files: File[], folder = current.value) {
    const existing = new Set(folder === current.value ? mediaStore.folderTree.files.map((file) => file.name) : [])
    const fresh = files.filter((file) => {
        if (existing.has(file.name)) {
            indexStore.msgAlert('warning', t('storage.fileExists', { name: file.name }), 4)
            return false
        }

        if (uploads.pending(channelId.value, folder, file.name)) {
            indexStore.msgAlert('warning', t('storage.alreadyQueued', { name: file.name }), 4)
            return false
        }

        return true
    })

    if (!fresh.length) {
        return
    }

    uploads.add(channelId.value, folder, fresh)
}

function uploadNfo(file: File) {
    // Saved as the folder's program sheet, whatever the file was called.
    upload([new File([file], 'tvshow.nfo', { type: 'text/xml' })])
}

async function cardArtwork(kind: ArtworkKind, file: File) {
    try {
        sheet.value = await uploadArtwork(channelId.value, current.value, kind, file)
        indexStore.msgAlert('success', t('storage.artwork.saved'), 2)
        await mediaStore.getTree(`/${current.value}`, false, true)
    } catch (e) {
        failed(e)
    }
}

async function onSheetSaved(next: MediaSheet) {
    if (!next.clip) {
        sheet.value = next
    }

    await mediaStore.getTree(`/${current.value}`, false, true)
    treeVersion.value++
}

function openLogoMarks(row: Row, kind: 'trim' | 'graphics' = 'graphics') {
    logoMarksKind.value = kind
    logoMarksLength.value = row.file?.duration ?? 0
    logoMarksPath.value = storageJoin(current.value, row.name)
}

async function openPreview(row: Row) {
    if (isProgram(row.file)) {
        preview.value = { name: row.name, options: null, failed: false, program: storageJoin(current.value, row.name) }

        return
    }

    if (isLive(row.file)) {
        preview.value = { name: row.name, options: null, failed: false, live: storageJoin(current.value, row.name) }

        return
    }

    const path = `/${storageJoin(current.value, row.name)}`

    try {
        const url = await createFilePreviewUrl(channelId.value, path)
        const ext = extension(row.name)

        preview.value = {
            name: row.name,
            failed: false,
            options: {
                liveui: false,
                controls: true,
                autoplay: true,
                playsinline: true,
                // The page says it in its own words, below the player.
                errorDisplay: false,
                preload: 'auto',
                sources: [
                    {
                        type: mediaType(row.name) === 'audio' ? `audio/${ext}` : `video/${ext}`,
                        src: url,
                    },
                ],
            },
        }
    } catch (e) {
        failed(e)
    }
}

const uploadAccept = computed(() =>
    [...configStore.playout.storage.extensions, ...IMAGE_TYPES, 'nfo', 'vtt'].map((ext) => `.${ext}`).join(','),
)
</script>
<template>
    <div class="max-w-[1440px] mx-auto px-4 sm:px-6 py-6 flex flex-col gap-4.5">
        <div class="flex flex-wrap items-center gap-x-4 gap-y-3">
            <div class="flex-[1_1_320px] min-w-0">
                <h1 class="m-0 text-2xl font-semibold">{{ t('storage.title') }}</h1>
                <nav :aria-label="t('storage.path')" class="flex flex-wrap items-center gap-1.5 mt-1 text-muted">
                    <template v-for="(crumb, index) in crumbs" :key="crumb.path">
                        <i v-if="index > 0" class="bi bi-chevron-right text-[10px]" aria-hidden="true" />
                        <span v-if="index === crumbs.length - 1" aria-current="page" class="text-base-content">
                            {{ crumb.name }}
                        </span>
                        <button
                            v-else
                            type="button"
                            class="bg-transparent border-0 p-0 text-inherit hover:text-base-content cursor-pointer"
                            @click="load(crumb.path)"
                            @dragover="allowFolderDrop"
                            @drop.prevent="dropOnFolder(crumb.path, $event)"
                        >
                            {{ crumb.name }}
                        </button>
                    </template>
                </nav>
            </div>
            <label
                class="flex items-center gap-2 bg-base-100 border border-line-strong rounded-field px-3 min-h-10.5 text-muted flex-[0_1_300px] min-w-48"
            >
                <i class="bi bi-search text-xs" aria-hidden="true" />
                <input
                    v-model="filter"
                    type="search"
                    :placeholder="t('storage.filter')"
                    :aria-label="t('storage.filter')"
                    class="bg-transparent border-0 text-base-content flex-1 min-w-0 outline-none"
                />
            </label>
            <button type="button" class="btn-quiet min-h-10.5" @click="showCreate = true">
                <i class="bi bi-folder-plus" aria-hidden="true" />{{ t('storage.newFolder') }}
            </button>
            <button type="button" class="btn-quiet min-h-10.5" @click="programEditor = { path: null }">
                <i class="bi bi-collection-play" aria-hidden="true" />{{ t('storage.program.new') }}
            </button>
            <button type="button" class="btn-quiet min-h-10.5 border-live/60" @click="liveEditor = { live: null }">
                <i class="bi bi-broadcast text-live" aria-hidden="true" />{{ t('storage.live.new') }}
            </button>
            <button type="button" class="btn-main min-h-10.5" @click="uploadInput?.click()">
                <i class="bi bi-upload" aria-hidden="true" />{{ t('storage.upload') }}
            </button>
            <input ref="uploadInput" type="file" multiple class="hidden" :accept="uploadAccept" @change="onPickFiles" />
        </div>

        <div class="flex flex-wrap gap-5 items-start">
            <aside
                :aria-label="t('storage.folders')"
                class="flex-[1_1_280px] w-full lg:max-w-[340px] flex flex-col gap-3.5"
            >
                <nav class="card-box p-3.5 flex flex-col gap-2.5">
                    <h2 class="m-0 text-[15px] font-semibold">{{ t('storage.folders') }}</h2>
                    <ul v-if="channelId" class="m-0 p-0 max-h-[60vh] overflow-y-auto">
                        <FolderTree
                            :key="channelId"
                            :channel-id="channelId"
                            path=""
                            :label="t('storage.root')"
                            :current="current"
                            :version="treeVersion"
                            @open="load"
                            @drop="dropOnFolder"
                        />
                    </ul>
                </nav>
                <section v-if="disk" :aria-label="t('storage.disk')" class="card-box px-4 py-3.5 flex flex-col gap-2">
                    <div class="flex flex-wrap justify-between gap-x-3 gap-y-0.5 text-[13px]">
                        <span class="text-muted whitespace-nowrap">{{ t('storage.disk') }}</span>
                        <span class="font-mono whitespace-nowrap">
                            {{
                                t('storage.diskFree', { free: fileSize(disk.free, 1), total: fileSize(disk.total, 1) })
                            }}
                        </span>
                    </div>
                    <div class="h-2 rounded bg-base-300 overflow-hidden">
                        <div
                            class="h-full"
                            :class="disk.free / disk.total < 0.1 ? 'bg-on-air' : 'bg-ok'"
                            :style="{ width: `${((disk.total - disk.free) / disk.total) * 100}%` }"
                        />
                    </div>
                </section>
            </aside>

            <main class="flex-[999_1_640px] min-w-0 flex flex-col gap-4">
                <LiveCard
                    v-if="isLiveFolder"
                    :channel-id="channelId"
                    :sheet="sheet"
                    :live="currentLive"
                    :next="liveNext"
                    :test="currentLive ? (liveTests.get(currentLive.path) ?? null) : null"
                    :testing="liveTesting"
                    @edit="liveEditor = { live: currentLive }"
                    @sheet="editorPath = current"
                    @test="testLive"
                    @artwork="cardArtwork"
                    @schedule="scheduleLive(currentLive?.path)"
                />
                <CommercialCard
                    v-else-if="commercialOf"
                    :folder="current"
                    :marked="commercialOf"
                    :summary="summary"
                    :busy="commercialBusy"
                    @unmark="commercialOf && setCommercial(commercialOf, false)"
                    @open="load"
                />
                <CommercialCard
                    v-else-if="identOf"
                    role="ident"
                    :folder="current"
                    :marked="identOf"
                    :summary="summary"
                    :busy="commercialBusy"
                    @unmark="identOf && setIdentFolder(identOf, false)"
                    @open="load"
                />
                <SheetCard
                    v-else-if="current && sheet"
                    :channel-id="channelId"
                    :folder="current"
                    :sheet="sheet"
                    :videos="videos.length"
                    :videos-with-sheet="videos.filter((file) => file.sheet).length"
                    @edit="editorPath = current"
                    @artwork="cardArtwork"
                    @upload-nfo="uploadNfo"
                    @open-folder="load"
                    @mark-commercial="setCommercial(current, true)"
                    @mark-ident="setIdentFolder(current, true)"
                />

                <section
                    :aria-label="t('storage.files')"
                    class="card-box relative"
                    @dragover="onDragOverFiles"
                    @dragleave.self="dropActive = false"
                    @drop.prevent="onDropFiles"
                >
                    <div class="flex flex-wrap items-center gap-x-3.5 gap-y-2.5 px-4 py-3 border-b border-line">
                        <h2 class="m-0 text-[15px] font-semibold">
                            {{ isLiveFolder ? t('storage.live.files') : t('storage.files') }}
                        </h2>
                        <span v-if="!isLiveFolder" class="font-mono text-xs bg-raised rounded-md px-2 py-1">{{
                            view === 'images' ? imagesSummary : summary
                        }}</span>
                        <div class="flex-auto" />
                        <div
                            v-if="!isLiveFolder"
                            role="group"
                            :aria-label="t('storage.show')"
                            class="inline-flex bg-base-200 border border-line-strong rounded-field p-[3px]"
                        >
                            <button
                                v-for="option in FILE_VIEWS"
                                :key="option"
                                type="button"
                                :aria-pressed="view === option"
                                class="border-0 rounded-md px-3 min-h-8 text-[13px] cursor-pointer inline-flex items-center gap-1.5"
                                :class="view === option ? 'bg-base-300 text-base-content' : 'bg-transparent text-muted'"
                                @click="view = option"
                            >
                                {{
                                    option === 'videos'
                                        ? t('storage.videos')
                                        : option === 'images'
                                          ? t('storage.images.tab')
                                          : t('storage.allFiles')
                                }}
                                <span v-if="option !== 'all'" class="font-mono text-xs">{{
                                    option === 'videos' ? videos.length : images.length
                                }}</span>
                            </button>
                        </div>
                    </div>

                    <div
                        v-if="selected.length"
                        class="bg-accent-soft border-b border-accent/30 px-4 py-2.5 flex flex-wrap items-center gap-x-3.5 gap-y-2 text-[13px]"
                    >
                        <span class="font-semibold">{{
                            t('storage.selected', { count: selected.length }, selected.length)
                        }}</span>
                        <button type="button" class="btn-quiet min-h-8.5 text-[13px]" @click="startMove([...selected])">
                            {{ t('storage.moveTo') }}
                        </button>
                        <button
                            type="button"
                            class="btn-quiet min-h-8.5 text-[13px] text-error"
                            @click="deleteNames = [...selected]"
                        >
                            {{ t('storage.delete') }}
                        </button>
                        <div class="flex-auto" />
                        <button type="button" class="link-accent text-base-content/80" @click="selected = []">
                            {{ t('storage.clearSelection') }}
                        </button>
                    </div>

                    <StorageImageGrid
                        v-if="view === 'images' && !isLiveFolder"
                        :images="shownImages"
                        :image-urls="imageUrls"
                        :image-dims="imageDims"
                        :loading="mediaStore.isLoading"
                        :downloading="downloading"
                        :filter="filter"
                        :poster-here="posterHere"
                        :backdrop-here="backdropHere"
                        :owner="artworkOwner"
                        @drag="(event, file) => dragRow(event, { name: file.name, folder: false, file })"
                        @open="openViewer"
                        @loaded="imageLoaded"
                        @failed="imageFailed"
                        @download="(file) => downloadFile({ name: file.name, folder: false, file })"
                        @rename="(file) => startRename({ name: file.name, folder: false, file })"
                        @remove="deleteNames = [$event]"
                    />

                    <div v-else class="relative overflow-x-auto">
                        <div
                            v-if="mediaStore.isLoading"
                            class="absolute inset-0 z-10 flex justify-center pt-10 bg-base-100/60"
                        >
                            <span class="loading loading-spinner loading-lg" />
                        </div>
                        <table class="w-full min-w-[760px] border-collapse text-[13px]">
                            <thead>
                                <tr class="text-left text-muted">
                                    <th class="ps-4 pe-2 py-2.5 w-8 font-medium">
                                        <input
                                            type="checkbox"
                                            class="checkbox checkbox-xs checkbox-accent rounded-[4px]"
                                            :checked="allSelected"
                                            :aria-label="t('storage.selectAll')"
                                            @change="toggleAll"
                                        />
                                    </th>
                                    <th class="px-2 py-2.5 font-medium">{{ t('storage.name') }}</th>
                                    <th class="px-2 py-2.5 font-medium w-20">{{ t('storage.duration') }}</th>
                                    <th class="px-2 py-2.5 font-medium w-24">{{ t('storage.size') }}</th>
                                    <th class="px-2 py-2.5 font-medium w-40">{{ t('storage.modified') }}</th>
                                    <th class="px-2 py-2.5 font-medium">{{ t('storage.guideColumn') }}</th>
                                    <th class="px-2 py-2.5 font-medium w-36">{{ t('storage.sheetColumn') }}</th>
                                    <th class="ps-2 pe-4 py-2.5 w-40">
                                        <span class="sr-only">{{ t('storage.actions') }}</span>
                                    </th>
                                </tr>
                            </thead>
                            <tbody>
                                <tr
                                    v-for="row in rows"
                                    :key="`${row.folder ? 'd' : 'f'}:${row.name}`"
                                    class="group border-t border-raised"
                                    :class="selected.includes(row.name) ? 'bg-accent-soft' : 'hover:bg-raised/60'"
                                    draggable="true"
                                    @dragstart="dragRow($event, row)"
                                    @dragover="row.folder && allowFolderDrop($event)"
                                    @drop.prevent="dropOnRow(row, $event)"
                                >
                                    <td class="ps-4 pe-2 py-2">
                                        <input
                                            type="checkbox"
                                            class="checkbox checkbox-xs checkbox-accent rounded-[4px]"
                                            :checked="selected.includes(row.name)"
                                            :aria-label="t('storage.select', { name: row.name })"
                                            @change="toggle(row.name)"
                                        />
                                    </td>
                                    <td class="px-2 py-2 sm:max-w-0 w-full">
                                        <button
                                            v-if="row.folder"
                                            type="button"
                                            class="flex items-center gap-2.5 bg-transparent border-0 p-0 text-inherit cursor-pointer min-h-7 max-w-full min-w-48"
                                            :aria-label="t('storage.open', { name: row.name })"
                                            @click="load(storageJoin(current, row.name))"
                                        >
                                            <i class="bi text-muted" :class="fileIcon(row)" aria-hidden="true" />
                                            <span class="truncate font-medium">{{ row.name }}</span>
                                            <FolderBadge
                                                :has-sheet="sheetFolders.includes(row.name)"
                                                :movie="movieFolders.includes(row.name)"
                                                :live="liveFolders.includes(row.name)"
                                                :lives="!current && row.name === LIVES_FOLDER"
                                                :commercial="commercialFolders.includes(row.name)"
                                                :ident="identFolders.includes(row.name)"
                                            />
                                        </button>
                                        <span
                                            v-else
                                            class="flex flex-wrap items-center gap-x-2.5 gap-y-1 min-h-7 min-w-48"
                                        >
                                            <img
                                                v-if="
                                                    row.file && isImage(row.name) && imageUrls.get(imageKey(row.file))
                                                "
                                                :src="imageUrls.get(imageKey(row.file))"
                                                alt=""
                                                class="size-7 shrink-0 rounded object-cover bg-base-300"
                                                loading="lazy"
                                                @load="imageLoaded($event, row.file)"
                                                @error="imageFailed(row.file)"
                                            />
                                            <i
                                                v-else
                                                class="bi"
                                                :class="[
                                                    fileIcon(row),
                                                    extension(row.name) === 'live' ? 'text-live' : 'text-muted',
                                                ]"
                                                aria-hidden="true"
                                            />
                                            <button
                                                v-if="isImage(row.name)"
                                                type="button"
                                                class="truncate max-w-[calc(100%-1.75rem)] bg-transparent border-0 p-0 text-inherit cursor-pointer hover:underline text-left"
                                                @click="openViewer(row.name)"
                                            >
                                                {{ row.name }}
                                            </button>
                                            <button
                                                v-else-if="isProgram(row.file)"
                                                type="button"
                                                class="truncate max-w-[calc(100%-1.75rem)] bg-transparent border-0 p-0 text-inherit cursor-pointer hover:underline text-left"
                                                :aria-label="t('storage.program.edit', { name: row.name })"
                                                @click="programEditor = { path: storageJoin(current, row.name) }"
                                            >
                                                <i class="bi bi-collection-play me-1" aria-hidden="true" />{{
                                                    row.name.replace(/\.program$/i, '')
                                                }}
                                            </button>
                                            <button
                                                v-else-if="isVideo(row.file)"
                                                type="button"
                                                class="truncate max-w-[calc(100%-1.75rem)] bg-transparent border-0 p-0 text-inherit cursor-pointer hover:underline text-left"
                                                :aria-label="t('storage.preview', { name: row.name })"
                                                @click="openPreview(row)"
                                            >
                                                {{ row.name }}
                                            </button>
                                            <button
                                                v-if="row.file?.trim && isMarkable(row.file)"
                                                type="button"
                                                class="shrink-0 text-[11px] text-accent-text border border-accent/50 rounded-md px-1.5 leading-4 bg-transparent cursor-pointer"
                                                :title="
                                                    t('storage.trim.badgeHint', {
                                                        from: clock(row.file.trim.from),
                                                        to: clock(row.file.trim.to),
                                                    })
                                                "
                                                @click="openLogoMarks(row, 'trim')"
                                            >
                                                <i class="bi bi-scissors" aria-hidden="true" />
                                                {{ t('storage.trim.badge') }}
                                            </button>
                                            <button
                                                v-if="row.file?.logo_marks && isMarkable(row.file)"
                                                type="button"
                                                class="shrink-0 text-[11px] text-after-clip border border-after-clip/50 rounded-md px-1.5 leading-4 bg-transparent cursor-pointer"
                                                :title="t('storage.logoMarks.badgeHint')"
                                                @click="openLogoMarks(row)"
                                            >
                                                {{ t('storage.logoMarks.badge') }}
                                            </button>
                                            <span
                                                v-if="conversionOf(row.name)"
                                                class="shrink-0 text-[11px] rounded-md px-1.5 leading-4 border"
                                                :class="
                                                    conversionOf(row.name)?.state === 'failed'
                                                        ? 'text-error border-error/50'
                                                        : 'text-muted border-line-strong'
                                                "
                                                :title="conversionOf(row.name)?.error ?? t('storage.conversion.hint')"
                                                role="status"
                                            >
                                                {{ conversionLabel(conversionOf(row.name)!) }}
                                            </span>
                                            <span
                                                v-if="!isImage(row.name) && !isVideo(row.file)"
                                                class="truncate"
                                                :class="row.file?.media === false ? 'text-muted' : ''"
                                            >
                                                {{ row.name }}
                                            </span>
                                            <span
                                                v-if="row.file?.unreadable"
                                                class="shrink-0 text-[11px] text-error border border-error/50 rounded-md px-1.5 leading-4"
                                                :title="t('storage.unreadableHint')"
                                            >
                                                <i class="bi bi-exclamation-triangle" aria-hidden="true" />
                                                {{ t('storage.unreadable') }}
                                            </span>
                                            <span
                                                v-else-if="row.file?.not_accepted"
                                                class="shrink-0 text-[11px] text-warning border border-warning/50 rounded-md px-1.5 leading-4"
                                                :title="t('storage.notAcceptedHint', { type: extension(row.name) })"
                                            >
                                                {{ t('storage.notAccepted', { type: extension(row.name) }) }}
                                            </span>
                                            <RouterLink
                                                v-if="row.file?.not_accepted && authStore.role !== 'user'"
                                                :to="{ name: 'settings-media', query: { channel: channelId } }"
                                                class="shrink-0 text-[11px] link-accent"
                                            >
                                                {{ t('storage.notAcceptedLink') }}
                                            </RouterLink>
                                            <span
                                                v-if="isLiveFolder && liveRole(row.name)"
                                                class="text-xs text-subtle whitespace-nowrap"
                                            >
                                                · {{ liveRole(row.name) }}
                                            </span>
                                        </span>
                                    </td>
                                    <td class="px-2 py-2 font-mono">
                                        {{
                                            isVideo(row.file) || isProgram(row.file)
                                                ? clock(row.file?.duration ?? 0)
                                                : ''
                                        }}
                                    </td>
                                    <td class="px-2 py-2 font-mono text-muted whitespace-nowrap">
                                        {{ row.file ? fileSize(row.file.size, 1) || '0 B' : '' }}
                                    </td>
                                    <td class="px-2 py-2 text-muted whitespace-nowrap">
                                        {{ row.file ? modifiedLabel(row.file) : '' }}
                                    </td>
                                    <td class="px-2 py-2 min-w-48">
                                        <span
                                            v-if="commercialOf && row.file && isVideo(row.file)"
                                            class="inline-flex items-center gap-2 whitespace-nowrap"
                                        >
                                            <span
                                                class="text-[11px] text-after-clip border border-after-clip/50 rounded px-1.5"
                                            >
                                                {{ t('onair.commercialTag') }}
                                            </span>
                                            <span class="text-muted">{{ t('storage.commercial.notInGuide') }}</span>
                                        </span>
                                        <span
                                            v-else-if="identOf && row.file && isVideo(row.file)"
                                            class="inline-flex items-center gap-2 whitespace-nowrap"
                                        >
                                            <span
                                                class="text-[11px] text-after-clip border border-after-clip/40 rounded px-1.5"
                                            >
                                                {{ t('onair.insertTag') }}
                                            </span>
                                            <span class="text-muted">{{ t('storage.ident.notInGuide') }}</span>
                                        </span>
                                        <span
                                            v-else-if="row.file && guide[row.name]?.title"
                                            class="block truncate max-w-64"
                                        >
                                            {{ guide[row.name]?.title }}
                                            <span v-if="guide[row.name]?.sub_title" class="text-muted">
                                                · {{ guide[row.name]?.sub_title }}
                                            </span>
                                        </span>
                                    </td>
                                    <td class="px-2 py-2">
                                        <template v-if="row.file && isVideo(row.file)">
                                            <button
                                                v-if="row.file.sheet"
                                                type="button"
                                                class="link-accent text-ok inline-flex items-center gap-1.5 whitespace-nowrap"
                                                @click="editorPath = storageJoin(current, row.name)"
                                            >
                                                <i class="bi bi-check-lg" aria-hidden="true" />{{
                                                    t('storage.ownSheet')
                                                }}
                                            </button>
                                            <span
                                                v-else-if="folderSheet"
                                                class="inline-flex items-center gap-2 whitespace-nowrap"
                                            >
                                                <span class="text-muted">
                                                    {{
                                                        folderSheet === 'movie'
                                                            ? t('storage.movieSheetUsed')
                                                            : t('storage.seriesSheetUsed')
                                                    }}
                                                </span>
                                                <button
                                                    type="button"
                                                    class="link-accent text-xs"
                                                    :aria-label="t('storage.createEpisodeSheet', { name: row.name })"
                                                    @click="editorPath = storageJoin(current, row.name)"
                                                >
                                                    + {{ t('storage.episodeShort') }}
                                                </button>
                                            </span>
                                            <button
                                                v-else
                                                type="button"
                                                class="link-accent whitespace-nowrap"
                                                @click="editorPath = storageJoin(current, row.name)"
                                            >
                                                + {{ t('storage.createSheet') }}
                                            </button>
                                        </template>
                                    </td>
                                    <td class="ps-2 pe-4 py-1.5">
                                        <div
                                            class="flex justify-end gap-0.5 opacity-100 sm:opacity-0 sm:group-hover:opacity-100 sm:group-focus-within:opacity-100"
                                        >
                                            <button
                                                v-if="!row.folder"
                                                type="button"
                                                class="btn-icon text-muted"
                                                :aria-label="t('storage.download', { name: row.name })"
                                                :title="t('storage.download', { name: row.name })"
                                                :disabled="downloading"
                                                @click="downloadFile(row)"
                                            >
                                                <i class="bi bi-download" aria-hidden="true" />
                                            </button>
                                            <button
                                                v-if="canPreview(row)"
                                                type="button"
                                                class="btn-icon text-muted"
                                                :aria-label="
                                                    isImage(row.name)
                                                        ? t('storage.images.view', { name: row.name })
                                                        : t('storage.preview', { name: row.name })
                                                "
                                                @click="isImage(row.name) ? openViewer(row.name) : openPreview(row)"
                                            >
                                                <i
                                                    class="bi"
                                                    :class="isImage(row.name) ? 'bi-eye' : 'bi-play-fill'"
                                                    aria-hidden="true"
                                                />
                                            </button>
                                            <button
                                                v-if="row.file && isMarkable(row.file)"
                                                type="button"
                                                class="btn-icon text-muted"
                                                :aria-label="t('storage.trim.open', { name: row.name })"
                                                :title="t('storage.trim.title')"
                                                @click="openLogoMarks(row, 'trim')"
                                            >
                                                <i class="bi bi-scissors" aria-hidden="true" />
                                            </button>
                                            <button
                                                v-if="row.file && isMarkable(row.file)"
                                                type="button"
                                                class="btn-icon text-muted"
                                                :aria-label="t('storage.logoMarks.open', { name: row.name })"
                                                :title="t('storage.logoMarks.title')"
                                                @click="openLogoMarks(row)"
                                            >
                                                <i class="bi bi-badge-tm" aria-hidden="true" />
                                            </button>
                                            <button
                                                type="button"
                                                class="btn-icon text-muted"
                                                :aria-label="t('storage.rename', { name: row.name })"
                                                @click="startRename(row)"
                                            >
                                                <i class="bi bi-pencil" aria-hidden="true" />
                                            </button>
                                            <button
                                                type="button"
                                                class="btn-icon text-muted"
                                                :aria-label="t('storage.move', { name: row.name })"
                                                @click="startMove([row.name])"
                                            >
                                                <i class="bi bi-arrow-right" aria-hidden="true" />
                                            </button>
                                            <button
                                                type="button"
                                                class="btn-icon text-error"
                                                :aria-label="t('storage.remove', { name: row.name })"
                                                @click="deleteNames = [row.name]"
                                            >
                                                <i class="bi bi-trash" aria-hidden="true" />
                                            </button>
                                        </div>
                                    </td>
                                </tr>
                            </tbody>
                        </table>
                        <p v-if="!rows.length && filter" class="m-0 px-4 py-6 text-muted">
                            {{ t('storage.noMatch', { filter }) }}
                        </p>
                        <p v-else-if="!rows.length && !mediaStore.isLoading" class="m-0 px-4 pt-6 pb-2 text-muted">
                            {{ t('storage.empty') }} {{ t('storage.emptyHint') }}
                        </p>
                    </div>

                    <button
                        type="button"
                        class="mx-4 mt-3 mb-4 w-[calc(100%-2rem)] border-[1.5px] border-dashed rounded-[10px] p-4.5 flex flex-wrap items-center justify-center gap-2.5 bg-transparent cursor-pointer"
                        :class="
                            dropActive
                                ? 'border-accent text-accent-text bg-accent-soft'
                                : 'border-line-strong text-muted'
                        "
                        @click="uploadInput?.click()"
                    >
                        <i class="bi bi-upload" aria-hidden="true" />
                        {{
                            dropActive
                                ? t('storage.dropRelease', { folder: crumbs[crumbs.length - 1]?.name })
                                : t('storage.dropHere')
                        }}
                    </button>
                </section>
            </main>
        </div>

        <SheetEditor
            v-if="editorPath !== null"
            :key="editorPath"
            :channel-id="channelId"
            :path="editorPath"
            @close="editorPath = null"
            @saved="onSheetSaved"
            @open="editorPath = $event"
        />

        <StorageFileDialogs
            v-model:rename-value="renameValue"
            :show-create="showCreate"
            v-model:new-folder-name="newFolderName"
            v-model:delete-recursive="deleteRecursive"
            v-model:move-target="moveTarget"
            :channel-id="channelId"
            :current="current"
            :rename-open="renameTarget !== null"
            :delete-names="deleteNames"
            :delete-has-folder="deleteHasFolder"
            :move-names="moveNames"
            @confirm-rename="finishRename"
            @confirm-create="finishCreate"
            @confirm-delete="finishDelete"
            @confirm-move="finishMove"
        />

        <GenericModal
            :show="preview !== null"
            :title="preview?.name ?? ''"
            :modal-action="() => (preview = null)"
            :hide-buttons="true"
        >
            <ProgramPreview v-if="preview?.program" :channel-id="channelId" :source="preview.program" />
            <LiveSignalPreview v-else-if="preview?.live" :channel-id="channelId" :path="preview.live" />
            <div v-else-if="preview" class="w-5xl max-w-full flex flex-col gap-3">
                <div class="w-full aspect-video bg-black rounded-field overflow-hidden">
                    <VideoPlayer
                        reference="previewPlayer"
                        :options="preview.options"
                        @error="preview && (preview.failed = true)"
                    />
                </div>
                <p v-if="preview.failed" class="m-0 text-[13px] text-error" role="alert">
                    {{ t('storage.previewFailed') }}
                </p>
            </div>
        </GenericModal>

        <LogoMarksEditor
            v-if="logoMarksPath !== null"
            :key="logoMarksPath"
            :channel-id="channelId"
            :path="logoMarksPath"
            :length="logoMarksLength"
            :initial-kind="logoMarksKind"
            :ident-folder="identOf"
            @close="logoMarksPath = null"
            @saved="refresh"
        />

        <ProgramEditor
            v-if="programEditor"
            :path="programEditor.path"
            :folder="current"
            @close="programEditor = null"
            @saved="
                () => {
                    programEditor = null
                    refresh()
                }
            "
        />

        <LiveEditor
            v-if="liveEditor"
            :channel-id="channelId"
            :live="liveEditor.live"
            :sheet="liveEditor.live ? sheet : null"
            @close="liveEditor = null"
            @saved="liveSaved"
        />

        <ImageViewer
            v-if="viewerIndex !== null && viewerImages.length"
            v-model="viewerIndex"
            :images="viewerImages"
            :folder="crumbs[crumbs.length - 1]?.name ?? ''"
            :poster="posterHere"
            :backdrop="backdropHere"
            :owner="artworkOwner"
            :can-use="Boolean(current)"
            :busy="viewerBusy"
            :downloading="downloading"
            @close="viewerIndex = null"
            @download="downloadFile({ name: $event, folder: false })"
            @use="useAsArtwork"
            @loaded="(key, dims) => imageDims.set(key, dims)"
        />
    </div>
</template>
