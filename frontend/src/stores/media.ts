import { defineStore } from 'pinia'

import { authFetch } from '@/composables/authFetch'
import { i18n } from '@/i18n'
import { useAuth } from './auth'
import { useConfig } from './config'
import { useIndex } from './index'

import { playlistOperations } from '../composables/helper'

const { genUID } = playlistOperations()

// Each kind of listing numbers its requests. An answer that a newer request
// overtook is dropped, so a slow listing started before an upload finished
// cannot hide the new file, nor show a folder the user already left.
let treeRequests = 0
let folderRequests = 0

export const useMedia = defineStore('media', {
    state: () => ({
        currentPath: '',
        crumbs: [] as Crumb[],
        folderTree: {
            source: '',
            parent: '',
            parent_folders: [],
            folders: [],
            files: [],
        } as FileFolderObject,
        folderList: {
            source: '',
            parent: '',
            folders: [],
        } as FolderObject,
        folderCrumbs: [] as Crumb[],
        isLoading: false,
    }),

    getters: {},
    actions: {
        /**
         * Load a storage folder. `foldersOnly` fills the folder picker list;
         * `allFiles` also lists files the channel cannot play (sheets, images).
         */
        async getTree(path: string, foldersOnly: boolean = false, allFiles: boolean = false) {
            if (!foldersOnly) {
                this.isLoading = true
            }

            const authStore = useAuth()
            const configStore = useConfig()
            const indexStore = useIndex()
            const id = configStore.channels[configStore.i]?.id
            const crumbs: Crumb[] = []
            let root = '/'
            const request = foldersOnly ? ++folderRequests : ++treeRequests
            const latest = () => request === (foldersOnly ? folderRequests : treeRequests)

            await authFetch<any>(`/api/file/${id}/browse`, {
                method: 'POST',
                headers: { ...configStore.contentType, ...authStore.authHeader },
                body: JSON.stringify({ source: path, folders_only: foldersOnly, all_files: allFiles }),
            })
                .then((data) => {
                    if (!latest()) {
                        return
                    }

                    const pathStr = `${data.parent}/` + data.source
                    const pathArr = pathStr.split('/')

                    if (path && path !== '/') {
                        for (const crumb of pathArr) {
                            if (crumb === data.parent) {
                                crumbs.push({ text: crumb, path: root })
                            } else if (crumb) {
                                root += crumb + '/'
                                crumbs.push({ text: crumb, path: root })
                            }
                        }
                    } else {
                        crumbs.push({ text: data.parent, path: '' })
                    }

                    if (foldersOnly) {
                        this.folderCrumbs = crumbs
                        data.parent_folders = data.parent_folders?.map((i: any) => ({ uid: genUID(), name: i })) ?? []
                        data.folders = Array.isArray(data.folders)
                            ? data.folders.map((i: any) => ({ uid: genUID(), name: i }))
                            : []
                        data.files = Array.isArray(data.files) ? data.files : []
                        this.folderList = data
                    } else {
                        this.currentPath = path
                        this.crumbs = crumbs
                        data.parent_folders = data.parent_folders?.map((i: any) => ({ uid: genUID(), name: i })) ?? []
                        data.folders = Array.isArray(data.folders)
                            ? data.folders.map((i: any) => ({ uid: genUID(), name: i }))
                            : []
                        data.files = Array.isArray(data.files) ? data.files : []
                        this.folderTree = data
                    }
                })
                .catch(() => {
                    if (latest()) {
                        indexStore.msgAlert('error', i18n.t('media.notExists'), 3)
                    }
                })

            if (foldersOnly || latest()) {
                this.isLoading = false
            }
        },
    },
})
