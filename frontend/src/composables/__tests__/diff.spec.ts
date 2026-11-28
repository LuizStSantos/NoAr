import { describe, expect, it } from 'vitest'

import { countChanges } from '../diff'

describe('countChanges', () => {
    it('counts the values that differ, at any depth', () => {
        expect(countChanges({ a: 1, b: { c: 'x', d: true } }, { a: 1, b: { c: 'y', d: false } })).toBe(2)
        expect(countChanges({ a: 1 }, { a: 1, b: 2 })).toBe(1)
    })

    it('compares numbers by meaning, as number inputs hand back strings', () => {
        expect(countChanges({ fps: 25 }, { fps: '25' })).toBe(0)
        expect(countChanges({ fps: 25 }, { fps: '25.5' })).toBe(1)
    })

    it('counts added or removed list items and the items that differ', () => {
        expect(countChanges([1, 2, 3], [1, 5])).toBe(2)
        expect(countChanges([], null)).toBe(0)
    })

    it('treats an empty value as an empty text', () => {
        expect(countChanges({ name: null }, { name: '' })).toBe(0)
        expect(countChanges({ name: undefined }, { name: 'x' })).toBe(1)
    })

    it('leaves out the playlist helpers kept in seconds', () => {
        expect(countChanges({ lengthInSec: 5, length: '00:00:05' }, { lengthInSec: 6, length: '00:00:05' })).toBe(0)
    })
})
