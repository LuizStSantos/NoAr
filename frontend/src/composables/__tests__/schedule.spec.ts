import { describe, expect, it } from 'vitest'

import {
    addDays,
    eventColor,
    EVERY_DAY,
    fileStem,
    formatLength,
    MONDAY_TO_FRIDAY,
    parentFolder,
    SCHEDULE_COLORS,
    secondsFromDay,
    secondsToTime,
    timeToSeconds,
    WEEKDAY_BITS,
} from '../schedule'

describe('schedule times', () => {
    it('reads HH:MM[:SS] as seconds since midnight', () => {
        expect(timeToSeconds('06:00')).toBe(21_600)
        expect(timeToSeconds('01:02:03.5')).toBe(3723.5)
        expect(timeToSeconds('00:00:00')).toBe(0)
    })

    it('writes seconds since midnight as HH:MM:SS, within one day', () => {
        expect(secondsToTime(3723.9)).toBe('01:02:03')
        expect(secondsToTime(86_400 + 61)).toBe('00:01:01')
        expect(secondsToTime(-5)).toBe('00:00:00')
    })

    it('writes lengths without hours when there are none', () => {
        expect(formatLength(210)).toBe('3:30')
        expect(formatLength(59.6)).toBe('1:00')
        expect(formatLength(3725)).toBe('1:02:05')
        expect(formatLength(-1)).toBe('0:00')
    })

    it('counts a time on the next day past 86400 seconds of the day', () => {
        expect(secondsFromDay('2026-11-28T23:59:00', '2026-11-28')).toBe(86_340)
        expect(secondsFromDay('2026-11-29 00:30:00.000-03:00', '2026-11-28')).toBe(86_400 + 1800)
        expect(secondsFromDay('2026-11-27T23:00:00', '2026-11-28')).toBe(-3600)
    })

    it('adds days across months, years and daylight saving changes', () => {
        expect(addDays('2026-12-31', 1)).toBe('2027-01-01')
        expect(addDays('2026-03-01', -1)).toBe('2026-02-28')
        expect(addDays('2026-10-31', 2)).toBe('2026-11-02')
    })
})

describe('schedule events', () => {
    it('colors lives, then events that interrupt, then those after the clip', () => {
        expect(eventColor({ kind: 'live', entry_mode: 'interrupt' })).toBe(SCHEDULE_COLORS.live)
        expect(eventColor({ kind: 'media', entry_mode: 'interrupt' })).toBe(SCHEDULE_COLORS.interrupt)
        expect(eventColor({ kind: 'media', entry_mode: 'after_clip' })).toBe(SCHEDULE_COLORS.after_clip)
    })

    it('keeps one weekday bit per day, Sunday first', () => {
        expect(WEEKDAY_BITS.reduce((all, bit) => all | bit, 0)).toBe(EVERY_DAY)
        // Monday (bit 2) to Friday (bit 32).
        expect(WEEKDAY_BITS.slice(1, 6).reduce((all, bit) => all | bit, 0)).toBe(MONDAY_TO_FRIDAY)
    })

    it('names files and folders of storage paths', () => {
        expect(fileStem('shows/2026/clip.final.mp4')).toBe('clip.final')
        expect(parentFolder('shows/2026/clip.mp4')).toBe('2026')
        expect(parentFolder('clip.mp4')).toBe('')
    })
})
