/**
 * Day arithmetic for the date picker. A day is a `YYYY-MM-DD` string, the
 * value a native date input gave. Every sum is done in UTC, so a daylight
 * saving change never moves a day.
 */

const DAY = /^\d{4}-\d{2}-\d{2}$/

function pad(value: number, length = 2): string {
    return String(value).padStart(length, '0')
}

function toDate(day: string): Date {
    const [year = 0, month = 1, date = 1] = day.split('-').map(Number)

    return new Date(Date.UTC(year, month - 1, date))
}

function fromDate(date: Date): string {
    return `${pad(date.getUTCFullYear(), 4)}-${pad(date.getUTCMonth() + 1)}-${pad(date.getUTCDate())}`
}

/** A real day such as `2027-01-31`; `2027-02-30` is not one. */
export function isDay(value: string | null | undefined): value is string {
    return typeof value === 'string' && DAY.test(value) && fromDate(toDate(value)) === value
}

/** The day at noon UTC, for `Intl` formatting with `timeZone: 'UTC'`. */
export function dayDate(day: string): Date {
    return new Date(toDate(day).getTime() + 12 * 3600 * 1000)
}

/** The day of a month (0 = January), kept inside the month: 31 February is its last day. */
export function dayOf(year: number, month: number, date: number): string {
    const last = new Date(Date.UTC(year, month + 1, 0)).getUTCDate()

    return fromDate(new Date(Date.UTC(year, month, Math.min(Math.max(date, 1), last))))
}

export function addDays(day: string, count: number): string {
    const date = toDate(day)
    date.setUTCDate(date.getUTCDate() + count)

    return fromDate(date)
}

/** The same day of another month, or its last day when that month is shorter. */
export function addMonths(day: string, count: number): string {
    const date = toDate(day)

    return dayOf(date.getUTCFullYear(), date.getUTCMonth() + count, date.getUTCDate())
}

export function startOfMonth(day: string): string {
    return `${day.slice(0, 8)}01`
}

export function endOfMonth(day: string): string {
    const date = toDate(day)

    return dayOf(date.getUTCFullYear(), date.getUTCMonth(), 31)
}

/** Days compare as strings: `YYYY-MM-DD` sorts in time order. */
export function inRange(day: string, min?: string, max?: string): boolean {
    return (!min || day >= min) && (!max || day <= max)
}

export function clampDay(day: string, min?: string, max?: string): string {
    if (min && day < min) {
        return min
    }

    return max && day > max ? max : day
}

/** 0 for Sunday … 6 for Saturday. */
export function weekday(day: string): number {
    return toDate(day).getUTCDay()
}

/**
 * The 42 days of a calendar page: six weeks that start on `firstWeekday`
 * (0 = Sunday) on or before the 1st of the month.
 */
export function monthGrid(year: number, month: number, firstWeekday: number): string[] {
    const first = dayOf(year, month, 1)
    const start = addDays(first, -((weekday(first) - firstWeekday + 7) % 7))

    return Array.from({ length: 42 }, (_, index) => addDays(start, index))
}

type LocaleWithWeek = Intl.Locale & {
    getWeekInfo?: () => { firstDay: number }
    weekInfo?: { firstDay: number }
}

/** The first day of the week in a language (0 = Sunday), Sunday when the browser cannot say. */
export function firstWeekday(locale: string): number {
    try {
        const info = new Intl.Locale(locale) as LocaleWithWeek
        const first = info.getWeekInfo?.().firstDay ?? info.weekInfo?.firstDay

        // Intl counts 1 = Monday … 7 = Sunday.
        return first ? first % 7 : 0
    } catch {
        return 0
    }
}

/** Today on this computer's calendar. */
export function todayDay(now = new Date()): string {
    return `${pad(now.getFullYear(), 4)}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
}
