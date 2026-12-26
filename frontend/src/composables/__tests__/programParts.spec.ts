import { describe, expect, it } from 'vitest'

import { partAt, partName, programParts } from '@/composables/programParts'

const program: AssembledProgram = {
    title: 'Jornal',
    segments: [
        { kind: 'block', source: 'Jornal/b1.mp4', in: 10, out: 610 },
        {
            kind: 'break',
            clips: [
                { source: 'Breaks/a.mp4', in: 0, out: 30 },
                { source: 'Breaks/b.mp4', in: 0, out: 15 },
            ],
        },
        { kind: 'block', source: 'Jornal/b2.mp4', in: 0, out: 900 },
        { kind: 'live', source: 'Lives/Rua/signal.live', in: 0, out: 300 },
    ],
}

describe('program parts', () => {
    it('places each block, break and live after the one before', () => {
        const parts = programParts(program)

        expect(parts.map((part) => [part.kind, part.number, part.start, part.length, part.clips])).toEqual([
            ['block', 1, 0, 600, 1],
            ['break', 1, 600, 45, 2],
            ['block', 2, 645, 900, 1],
            ['live', 1, 1545, 300, 1],
        ])
        expect(parts[1]?.source).toBe('Breaks/a.mp4')
    })

    it('finds the part on air, and keeps the last one at the end', () => {
        const parts = programParts(program)

        expect(partAt(parts, 0)).toBe(0)
        expect(partAt(parts, 599.5)).toBe(0)
        expect(partAt(parts, 600)).toBe(1)
        expect(partAt(parts, 700)).toBe(2)
        expect(partAt(parts, 5000)).toBe(3)
        expect(partAt([], 10)).toBe(-1)
    })

    it('names a part with its number among its kind', () => {
        const parts = programParts(program)
        const t = (key: string, values: Record<string, unknown>) => `${key} ${values.number}/${values.total}`

        expect(partName(t, parts, parts[2]!)).toBe('onair.part.block 2/2')
        expect(partName(t, parts, parts[1]!)).toBe('onair.part.break 1/1')
    })
})
