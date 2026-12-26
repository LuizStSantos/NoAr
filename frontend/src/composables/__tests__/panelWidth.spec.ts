import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { PANEL_MAX_WIDTH, PANEL_MIN_WIDTH, clampWidth, usePanelWidth } from '@/composables/panelWidth'

describe('clampWidth', () => {
    it('rounds and keeps the width between the limits', () => {
        expect(clampWidth(412.6)).toBe(413)
        expect(clampWidth(10)).toBe(PANEL_MIN_WIDTH)
        expect(clampWidth(5000)).toBe(PANEL_MAX_WIDTH)
        expect(clampWidth(700, 240, 500)).toBe(500)
    })

    it('never goes under the minimum, even when the row leaves less', () => {
        expect(clampWidth(300, 240, 100)).toBe(240)
    })
})

describe('usePanelWidth', () => {
    let kept: Map<string, string>

    beforeEach(() => {
        kept = new Map()
        vi.stubGlobal('localStorage', {
            getItem: (key: string) => kept.get(key) ?? null,
            setItem: (key: string, value: string) => kept.set(key, value),
            removeItem: (key: string) => kept.delete(key),
        })
    })

    afterEach(() => vi.unstubAllGlobals())

    it('keeps the page width until the edge is dragged', () => {
        const panel = usePanelWidth('library', 600)

        expect(panel.width.value).toBeNull()
        expect(panel.panelClass.value).toBe('')
        expect(panel.panelStyle.value).toEqual({})
    })

    it('remembers a dragged width and gives it back on the next visit', () => {
        usePanelWidth('library', 600).set(480.4)

        const again = usePanelWidth('library', 600)

        expect(kept.get('library')).toBe('480')
        expect(again.width.value).toBe(480)
        expect(again.panelClass.value).toBe('panel-sized')
        expect(again.panelStyle.value).toEqual({ '--panel-width': '480px', '--panel-reserve': '600px' })
    })

    it('forgets the width on reset, and ignores what it cannot read', () => {
        const panel = usePanelWidth('library', 600)

        panel.set(520)
        panel.reset()
        expect(panel.width.value).toBeNull()
        expect(kept.has('library')).toBe(false)

        kept.set('library', 'wide')
        expect(usePanelWidth('library', 600).width.value).toBeNull()
        kept.set('library', '99999')
        expect(usePanelWidth('library', 600).width.value).toBe(PANEL_MAX_WIDTH)
    })
})
