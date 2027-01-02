import { describe, expect, it } from 'vitest'

import {
    addDays,
    addMonths,
    clampDay,
    dayOf,
    endOfMonth,
    firstWeekday,
    inRange,
    isDay,
    monthGrid,
    startOfMonth,
    todayDay,
} from '../datePicker'

describe('date picker days', () => {
    it('accepts real days only', () => {
        expect(isDay('2027-01-31')).toBe(true)
        expect(isDay('2028-02-29')).toBe(true)
        expect(isDay('2027-02-29')).toBe(false)
        expect(isDay('2027-13-01')).toBe(false)
        expect(isDay('2027-1-1')).toBe(false)
        expect(isDay('')).toBe(false)
        expect(isDay(undefined)).toBe(false)
    })

    it('adds days across months, years and daylight saving', () => {
        expect(addDays('2026-12-31', 1)).toBe('2027-01-01')
        expect(addDays('2027-03-01', -1)).toBe('2027-02-28')
        // Brazil and Europe change clocks around these days.
        expect(addDays('2026-10-31', 1)).toBe('2026-11-01')
        expect(addDays('2027-03-28', 1)).toBe('2027-03-29')
        expect(addDays('2027-01-05', -7)).toBe('2026-12-29')
    })

    it('keeps the day of the month, or the last day of a shorter month', () => {
        expect(addMonths('2027-01-31', 1)).toBe('2027-02-28')
        expect(addMonths('2028-01-31', 1)).toBe('2028-02-29')
        expect(addMonths('2027-03-15', -3)).toBe('2026-12-15')
        expect(addMonths('2027-05-31', 12)).toBe('2028-05-31')
        expect(dayOf(2027, 1, 31)).toBe('2027-02-28')
        expect(dayOf(2027, 12, 1)).toBe('2028-01-01')
        expect(startOfMonth('2027-02-17')).toBe('2027-02-01')
        expect(endOfMonth('2027-02-17')).toBe('2027-02-28')
    })

    it('keeps a day inside its range', () => {
        expect(inRange('2027-01-05', '2027-01-01', '2027-01-31')).toBe(true)
        expect(inRange('2026-12-31', '2027-01-01')).toBe(false)
        expect(inRange('2027-02-01', undefined, '2027-01-31')).toBe(false)
        expect(clampDay('2026-12-31', '2027-01-01', '2027-01-31')).toBe('2027-01-01')
        expect(clampDay('2027-02-10', '2027-01-01', '2027-01-31')).toBe('2027-01-31')
        expect(clampDay('2027-01-10')).toBe('2027-01-10')
    })

    it('lays a month out in six weeks from the first day of the week', () => {
        // 1 January 2027 is a Friday.
        const sunday = monthGrid(2027, 0, 0)
        expect(sunday).toHaveLength(42)
        expect(sunday[0]).toBe('2026-12-27')
        expect(sunday[5]).toBe('2027-01-01')
        expect(sunday[41]).toBe('2027-02-06')

        const monday = monthGrid(2027, 0, 1)
        expect(monday[0]).toBe('2026-12-28')
        expect(monday[4]).toBe('2027-01-01')

        // A month that starts on the first day of the week starts the page.
        expect(monthGrid(2027, 1, 1)[0]).toBe('2027-02-01')
    })

    it('reads the first day of the week from the language', () => {
        expect(firstWeekday('pt-BR')).toBe(0)
        expect(firstWeekday('en-US')).toBe(0)
        expect([0, 1]).toContain(firstWeekday('de-DE'))
        expect(firstWeekday('not a locale')).toBe(0)
    })

    it('names today from the local calendar', () => {
        expect(todayDay(new Date(2027, 0, 2, 23, 59))).toBe('2027-01-02')
        expect(todayDay(new Date(2027, 0, 2, 0, 0))).toBe('2027-01-02')
    })
})
