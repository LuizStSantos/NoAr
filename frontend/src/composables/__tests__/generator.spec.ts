import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { orderFlags, parseSetup, readSetup, saveSetup, sourceKind } from '@/composables/generator'

describe('orderFlags', () => {
    it('gives the API its flags', () => {
        expect(orderFlags('name')).toEqual({ shuffle: false, newest: false })
        expect(orderFlags('shuffled')).toEqual({ shuffle: true, newest: false })
        expect(orderFlags('newest')).toEqual({ shuffle: false, newest: true })
    })
})

describe('sourceKind', () => {
    it('tells folders, files and programs apart', () => {
        expect(sourceKind('Series/Kitchen Stories')).toBe('folder')
        expect(sourceKind('Series/Kitchen Stories/S01E01.mp4')).toBe('file')
        expect(sourceKind('News/Morning News.program')).toBe('program')
        expect(sourceKind('News/Morning News.PROGRAM')).toBe('program')
        // A dot in a folder's name does not make it a file.
        expect(sourceKind('Shows/Season.01')).toBe('folder')
        expect(sourceKind('Shows/Vol.2')).toBe('folder')
    })
})

describe('parseSetup', () => {
    it('reads a kept setup and repairs what it cannot use', () => {
        const setup = parseSetup(
            JSON.stringify({
                mode: 'blocks',
                folders: {
                    paths: ['Kids', 4],
                    whole: 'yes',
                    order: 'newest',
                    idents: ['Vinhetas'],
                    latest: ['Kids', 'Gone'],
                },
                blocks: [
                    {
                        start: '06:00:00',
                        duration: '02:00:00',
                        order: 'shuffled',
                        paths: ['Docs', 'Basf'],
                        idents: [],
                        latest: ['Basf'],
                    },
                    { start: 'six', order: 'random', paths: 'Docs' },
                    null,
                ],
            }),
        )

        expect(setup).toEqual({
            mode: 'blocks',
            // Kept apart unless turned off.
            apart: true,
            // A newest-only folder no longer picked is dropped.
            folders: { paths: ['Kids'], whole: false, order: 'newest', idents: ['Vinhetas'], latest: ['Kids'] },
            blocks: [
                {
                    start: '06:00:00',
                    duration: '02:00:00',
                    order: 'shuffled',
                    paths: ['Docs', 'Basf'],
                    idents: [],
                    latest: ['Basf'],
                },
                { start: '00:00:00', duration: '02:00:00', order: 'name', paths: [], idents: [], latest: [] },
            ],
        })
    })

    it('gives nothing for nothing or for broken text', () => {
        expect(parseSetup(null)).toBeNull()
        expect(parseSetup('{')).toBeNull()
    })
})

describe('readSetup and saveSetup', () => {
    let kept: Map<string, string>

    beforeEach(() => {
        kept = new Map()
        vi.stubGlobal('localStorage', {
            getItem: (key: string) => kept.get(key) ?? null,
            setItem: (key: string, value: string) => kept.set(key, value),
        })
    })

    afterEach(() => vi.unstubAllGlobals())

    it('keeps the setup per channel', () => {
        const setup = {
            mode: 'folders' as const,
            apart: false,
            folders: {
                paths: ['Series/Kitchen Stories'],
                whole: false,
                order: 'shuffled' as const,
                idents: ['Vinhetas'],
                latest: ['Series/Kitchen Stories'],
            },
            blocks: [],
        }

        saveSetup(1, setup)

        expect(readSetup(1)).toEqual(setup)
        expect(readSetup(2)).toBeNull()
    })
})
