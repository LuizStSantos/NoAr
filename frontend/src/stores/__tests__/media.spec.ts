import { createPinia, setActivePinia } from 'pinia'
import { beforeEach, describe, expect, it, vi } from 'vitest'

import { useMedia } from '../media'

// Each browse request waits until the test answers it, in any order.
const answers: Array<(data: unknown) => void> = []

vi.mock('@/composables/authFetch', () => ({
    authFetch: vi.fn(() => new Promise((resolve) => answers.push(resolve))),
}))
vi.mock('@/i18n', () => ({ i18n: { t: (key: string) => key } }))
vi.mock('../auth', () => ({ useAuth: () => ({ authHeader: {} }) }))
vi.mock('../config', () => ({ useConfig: () => ({ channels: [{ id: 1 }], i: 0, contentType: {} }) }))
vi.mock('../index', () => ({ useIndex: () => ({ msgAlert: vi.fn() }) }))

function listing(source: string, files: string[]) {
    return {
        source,
        parent: 'Media',
        parent_folders: [],
        folders: [],
        files: files.map((name) => ({ name, duration: 0 })),
    }
}

describe('the Storage listing', () => {
    beforeEach(() => {
        setActivePinia(createPinia())
        answers.length = 0
    })

    it('keeps the newer listing when an older one answers last', async () => {
        const media = useMedia()
        const older = media.getTree('', false, true)
        const newer = media.getTree('', false, true)

        answers[1]!(listing('', ['clip.mp4', 'captions.vtt']))
        await newer
        answers[0]!(listing('', ['clip.mp4']))
        await older

        expect(media.folderTree.files.map((file) => file.name)).toEqual(['clip.mp4', 'captions.vtt'])
        expect(media.isLoading).toBe(false)
    })

    it('stays on the folder opened last', async () => {
        const media = useMedia()
        const left = media.getTree('News')
        const opened = media.getTree('Series')

        answers[1]!(listing('Series', ['episode.mp4']))
        await opened
        answers[0]!(listing('News', ['bulletin.mp4']))
        await left

        expect(media.currentPath).toBe('Series')
        expect(media.folderTree.files.map((file) => file.name)).toEqual(['episode.mp4'])
    })

    it('keeps the file list when the folder picker answers', async () => {
        const media = useMedia()
        const tree = media.getTree('', false, true)
        const picker = media.getTree('', true)

        answers[0]!(listing('', ['clip.mp4']))
        await tree
        answers[1]!({ ...listing('', []), folders: ['News'] })
        await picker

        expect(media.folderTree.files.map((file) => file.name)).toEqual(['clip.mp4'])
        expect(media.folderList.folders.map((folder) => folder.name)).toEqual(['News'])
    })
})
