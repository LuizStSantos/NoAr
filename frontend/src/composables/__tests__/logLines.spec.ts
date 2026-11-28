import { describe, expect, it } from 'vitest'

import { foldRepeats, parseLog, showsLevel } from '../logLines'

/** A line as the server writes it to a channel's log. */
function entry(time: string, level: string, message: string): string {
    return `<span class="log-gray">[2026-11-28 ${time}.123456]</span> <span class="level-${level.toLowerCase()}">[${level.padStart(5)}]</span> ${message}`
}

describe('parseLog', () => {
    it('turns the marked parts of a line into plain text, never HTML', () => {
        const [line] = parseLog(
            entry(
                '10:00:01',
                'INFO',
                'Play <span class="log-addr">/data/media/a&amp;b.mp4</span> for <span class="log-number">30</span> s &lt;b&gt;',
            ),
        )

        expect(line).toMatchObject({ id: 0, time: '10:00:01', level: 'INFO' })
        expect(line?.stamp).toBe('2026-11-28 10:00:01.123456')
        expect(line?.parts).toEqual([
            { text: 'Play ', kind: null },
            { text: '/data/media/a&b.mp4', kind: 'log-addr' },
            { text: ' for ', kind: null },
            { text: '30', kind: 'log-number' },
            { text: ' s <b>', kind: null },
        ])
        expect(line?.plain).toBe('Play /data/media/a&b.mp4 for 30 s <b>')
    })

    it('adds lines that start no entry to the entry above, and numbers entries from firstId', () => {
        const lines = parseLog(
            [
                entry('10:00:01', 'WARNING', 'Slow switch:'),
                '  clip   2.1 s',
                '',
                entry('10:00:02', 'TRACE', 'Something else'),
            ].join('\n'),
            40,
        )

        expect(lines.map((line) => [line.id, line.level, line.plain])).toEqual([
            [40, 'WARN', 'Slow switch:\n  clip   2.1 s'],
            [41, null, 'Something else'],
        ])
    })

    it('keeps text before the first entry as a line of its own', () => {
        expect(parseLog('plain text\r\n')).toEqual([
            {
                id: 0,
                stamp: '',
                time: '',
                level: null,
                parts: [{ text: 'plain text', kind: null }],
                plain: 'plain text',
            },
        ])
    })
})

describe('showsLevel', () => {
    it('shows only its own level, errors with fatal ones, and everything for DEBUG', () => {
        expect(showsLevel('INFO', 'INFO')).toBe(true)
        expect(showsLevel('INFO', 'WARN')).toBe(false)
        expect(showsLevel('ERROR', 'FATAL')).toBe(true)
        expect(showsLevel('WARN', 'ERROR')).toBe(false)
        expect(showsLevel('DEBUG', 'FATAL')).toBe(true)
        expect(showsLevel('ERROR', null)).toBe(true)
    })
})

describe('foldRepeats', () => {
    const lines = parseLog(
        [
            entry('10:00:01', 'INFO', 'Start'),
            entry('10:00:02', 'ERROR', 'Retry 1 of <span class="log-number">10</span>'),
            entry('10:00:03', 'ERROR', 'Retry 2 of <span class="log-number">10</span>'),
            entry('10:00:04', 'ERROR', 'Retry 3 of <span class="log-number">10</span>'),
            entry('10:00:05', 'ERROR', 'Retry 4 of <span class="log-number">10</span>'),
            entry('10:00:06', 'WARN', 'Retry 5 of 10'),
            entry('10:00:07', 'WARN', 'Retry 6 of 10'),
        ].join('\n'),
    )

    it('folds three or more lines that differ only in their numbers under the first one', () => {
        const rows = foldRepeats(lines, new Set())

        expect(rows.map((row) => [row.line.id, row.folded?.lines.map((line) => line.id)])).toEqual([
            [0, undefined],
            [1, undefined],
            [1, [2, 3, 4]],
            // A run of two, at another level, stays as it is.
            [5, undefined],
            [6, undefined],
        ])
        expect(rows[2]?.folded).toMatchObject({ first: '10:00:03', last: '10:00:05' })
    })

    it('leaves a run open when its first line is in open', () => {
        expect(foldRepeats(lines, new Set([1])).map((row) => row.line.id)).toEqual([0, 1, 2, 3, 4, 5, 6])
    })
})
