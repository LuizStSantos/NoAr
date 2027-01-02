<script setup lang="ts">
import { computed, nextTick, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import { onClickOutside, useEventListener } from '@vueuse/core'

import {
    addDays,
    addMonths,
    clampDay,
    dayDate,
    dayOf,
    endOfMonth,
    firstWeekday,
    inRange,
    isDay,
    monthGrid,
    startOfMonth,
    todayDay,
    weekday,
} from '@/composables/datePicker'

/**
 * A day picker in NoAr's look and language, in place of the browser's own,
 * which follows the browser's language and cannot take the theme. A button
 * shows the day and opens a calendar under it: arrows move a day or a week,
 * Page Up and Page Down a month (with Shift a year), Home and End the week,
 * Enter picks, Escape closes. The value is a `YYYY-MM-DD` day, as the date
 * input gave, or '' while `clearable` and no day is set.
 *
 * Classes and other attributes go to the button. Put it in a `div`, not a
 * `label`: a label would send clicks on the calendar back to the button.
 */
defineOptions({ inheritAttrs: false })

const props = withDefaults(
    defineProps<{
        /** What the day is for: the calendar's name, read with the day by screen readers. */
        label: string
        min?: string
        max?: string
        /** The day that Today picks and the calendar marks, when it is not this computer's date. */
        today?: string
        /** The day can be left empty. */
        clearable?: boolean
        /** `field` looks like a form field; `bare` leaves the button's look to the classes given. */
        variant?: 'field' | 'bare'
        /** The button's text; the day by default. */
        text?: string
        /** The button's text while no day is set. */
        placeholder?: string
        /** A calendar icon before the text of a `bare` button. */
        icon?: boolean
        disabled?: boolean
    }>(),
    {
        min: undefined,
        max: undefined,
        today: undefined,
        variant: 'field',
        text: undefined,
        placeholder: undefined,
    },
)

const day = defineModel<string>({ required: true })

const { t, locale } = useI18n()
const id = useId()

const root = ref<HTMLElement>()
const trigger = ref<HTMLButtonElement>()
const panel = ref<HTMLElement>()
const grid = ref<HTMLElement>()
const open = ref(false)
/** The day with keyboard focus in the calendar; its month is the one shown. */
const focused = ref(todayDay())
const place = ref({ top: 0, left: 0, width: 304 })

const now = computed(() => (isDay(props.today) ? props.today : todayDay()))
const lower = computed(() => (isDay(props.min) ? props.min : undefined))
const upper = computed(() => (isDay(props.max) ? props.max : undefined))
const hasDay = computed(() => isDay(day.value))
const year = computed(() => Number(focused.value.slice(0, 4)))
const month = computed(() => Number(focused.value.slice(5, 7)) - 1)
const weekStart = computed(() => firstWeekday(locale.value))
const weeks = computed(() => {
    const days = monthGrid(year.value, month.value, weekStart.value)

    return Array.from({ length: 6 }, (_, row) => days.slice(row * 7, row * 7 + 7))
})

function format(options: Intl.DateTimeFormatOptions) {
    return new Intl.DateTimeFormat(locale.value, { ...options, timeZone: 'UTC' })
}

function capitalize(text: string): string {
    return text.charAt(0).toLocaleUpperCase(locale.value) + text.slice(1)
}

const fullFormat = computed(() => format({ weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }))
const shortFormat = computed(() => format({ weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' }))
const weekdays = computed(() => {
    const short = format({ weekday: 'short' })
    const long = format({ weekday: 'long' })

    // 1 January 2023 was a Sunday.
    return Array.from({ length: 7 }, (_, index) => {
        const date = dayDate(dayOf(2023, 0, 1 + ((weekStart.value + index) % 7)))

        return { short: short.format(date).replace(/\.$/, ''), long: long.format(date) }
    })
})
const months = computed(() => {
    const name = format({ month: 'long' })

    return Array.from({ length: 12 }, (_, index) => capitalize(name.format(dayDate(dayOf(2023, index, 1)))))
})
const years = computed(() => {
    const current = Number(now.value.slice(0, 4))
    const first = Math.min(lower.value ? Number(lower.value.slice(0, 4)) : current - 100, year.value)
    const last = Math.max(upper.value ? Number(upper.value.slice(0, 4)) : current + 10, year.value)

    return Array.from({ length: last - first + 1 }, (_, index) => last - index)
})
const monthTitle = computed(() => capitalize(format({ month: 'long', year: 'numeric' }).format(dayDate(focused.value))))
const noPrevious = computed(() => Boolean(lower.value && startOfMonth(focused.value) <= lower.value))
const noNext = computed(() => Boolean(upper.value && endOfMonth(focused.value) >= upper.value))

const shown = computed(() => {
    if (!hasDay.value) {
        return props.placeholder ?? t('datePicker.none')
    }

    return props.text ?? capitalize(shortFormat.value.format(dayDate(day.value)))
})
const spoken = computed(() => (hasDay.value ? fullFormat.value.format(dayDate(day.value)) : t('datePicker.none')))

function full(value: string): string {
    return fullFormat.value.format(dayDate(value))
}

function allowed(value: string): boolean {
    return inRange(value, lower.value, upper.value)
}

function dayClass(value: string): string {
    if (!allowed(value)) {
        return 'opacity-30 cursor-not-allowed'
    }
    if (value === day.value) {
        return 'bg-accent text-accent-content font-semibold'
    }

    const outside = value.slice(0, 7) !== focused.value.slice(0, 7) ? 'text-subtle' : ''
    const today = value === now.value ? 'ring-1 ring-inset ring-accent text-accent-text font-semibold' : ''

    return `${outside} ${today} hover:bg-raised cursor-pointer`
}

/** Fixed under the button (above it when there is no room below), so no scrolling box cuts it. */
async function position() {
    const box = trigger.value?.getBoundingClientRect()

    if (!box) {
        return
    }

    const width = Math.min(304, window.innerWidth - 16)
    const height = panel.value?.offsetHeight ?? 380
    const fitsBelow = window.innerHeight - box.bottom - 12 >= height
    const top = fitsBelow || box.top < height + 12 ? box.bottom + 6 : box.top - height - 6
    const left = Math.min(Math.max(8, box.left), window.innerWidth - width - 8)

    place.value = { top: Math.max(8, top), left, width }

    // A transformed or filtered ancestor moves what "fixed" means: correct by what actually landed.
    await nextTick()
    const landed = panel.value?.getBoundingClientRect()

    if (landed && (Math.abs(landed.left - left) > 1 || Math.abs(landed.top - place.value.top) > 1)) {
        place.value = {
            top: place.value.top - (landed.top - place.value.top),
            left: left - (landed.left - left),
            width,
        }
    }
}

async function focusDay() {
    await nextTick()
    grid.value?.querySelector<HTMLElement>(`[data-day="${focused.value}"]`)?.focus()
}

async function show() {
    if (props.disabled || open.value) {
        return
    }

    focused.value = clampDay(hasDay.value ? day.value : now.value, lower.value, upper.value)
    open.value = true
    await nextTick()
    await position()
    focusDay()
}

function hide(returnFocus = true) {
    if (!open.value) {
        return
    }

    open.value = false

    if (returnFocus) {
        trigger.value?.focus()
    }
}

function toggle() {
    if (open.value) {
        hide()
    } else {
        show()
    }
}

function pick(value: string) {
    if (!allowed(value)) {
        return
    }

    day.value = value
    hide()
}

function clear() {
    day.value = ''
    hide()
}

function showMonth(value: string, keepFocus = false) {
    focused.value = clampDay(value, lower.value, upper.value)

    if (!keepFocus) {
        focusDay()
    }
}

function column(value: string): number {
    return (weekday(value) - weekStart.value + 7) % 7
}

function move(event: KeyboardEvent) {
    const steps: Record<string, () => string> = {
        ArrowLeft: () => addDays(focused.value, -1),
        ArrowRight: () => addDays(focused.value, 1),
        ArrowUp: () => addDays(focused.value, -7),
        ArrowDown: () => addDays(focused.value, 7),
        PageUp: () => addMonths(focused.value, event.shiftKey ? -12 : -1),
        PageDown: () => addMonths(focused.value, event.shiftKey ? 12 : 1),
        Home: () => addDays(focused.value, -column(focused.value)),
        End: () => addDays(focused.value, 6 - column(focused.value)),
    }
    const step = steps[event.key]

    if (!step) {
        return
    }

    event.preventDefault()
    showMonth(step())
}

/** Escape on the button closes the calendar, not the dialog around it. */
function escape(event: KeyboardEvent) {
    if (open.value) {
        event.preventDefault()
        event.stopPropagation()
        hide()
    }
}

function leave(event: FocusEvent) {
    const next = event.relatedTarget as Node | null

    if (open.value && next && !root.value?.contains(next)) {
        hide(false)
    }
}

onClickOutside(root, () => hide(false))
useEventListener(window, 'resize', () => open.value && position())
useEventListener(
    window,
    'scroll',
    (event: Event) => open.value && !panel.value?.contains(event.target as Node) && position(),
    {
        capture: true,
        passive: true,
    },
)
</script>
<template>
    <div ref="root" class="relative min-w-0" :class="variant === 'bare' ? 'inline-flex' : ''" @focusout="leave">
        <button
            ref="trigger"
            type="button"
            v-bind="$attrs"
            :class="
                variant === 'field'
                    ? 'field-input flex items-center gap-2 text-start cursor-pointer disabled:cursor-not-allowed disabled:opacity-60'
                    : 'inline-flex items-center gap-2 cursor-pointer disabled:cursor-not-allowed disabled:opacity-60'
            "
            :disabled="disabled"
            :aria-label="`${label}: ${spoken}`"
            aria-haspopup="dialog"
            :aria-expanded="open"
            :aria-controls="open ? `${id}-calendar` : undefined"
            :data-value="day"
            @click="toggle"
            @keydown.down.prevent="show"
            @keydown.esc="escape"
        >
            <i v-if="variant === 'field' || icon" class="bi bi-calendar3 text-muted" aria-hidden="true" />
            <span class="truncate" :class="hasDay ? '' : 'text-subtle'">{{ shown }}</span>
        </button>

        <div
            v-if="open"
            :id="`${id}-calendar`"
            ref="panel"
            role="dialog"
            :aria-label="label"
            class="fixed z-[70] bg-base-100 text-base-content border border-line-strong rounded-box shadow-2xl p-3 text-sm font-normal normal-case tracking-normal text-start"
            :style="{ top: `${place.top}px`, left: `${place.left}px`, width: `${place.width}px` }"
            @keydown.esc.stop.prevent="hide()"
        >
            <div class="flex items-center gap-1 mb-2">
                <button
                    type="button"
                    class="btn-icon flex-none"
                    :aria-label="t('datePicker.previousMonth')"
                    :disabled="noPrevious"
                    @click="showMonth(addMonths(focused, -1), true)"
                >
                    <i class="bi bi-chevron-left text-xs" aria-hidden="true" />
                </button>
                <select
                    class="field-input min-h-9 px-2 text-sm flex-1 min-w-0 cursor-pointer"
                    :aria-label="t('datePicker.month')"
                    :value="month"
                    @change="
                        showMonth(
                            dayOf(year, Number(($event.target as HTMLSelectElement).value), Number(focused.slice(8))),
                            true,
                        )
                    "
                >
                    <option v-for="(name, index) in months" :key="index" :value="index">{{ name }}</option>
                </select>
                <select
                    class="field-input min-h-9 px-2 text-sm w-[5.5rem] flex-none font-mono cursor-pointer"
                    :aria-label="t('datePicker.year')"
                    :value="year"
                    @change="
                        showMonth(
                            dayOf(Number(($event.target as HTMLSelectElement).value), month, Number(focused.slice(8))),
                            true,
                        )
                    "
                >
                    <option v-for="value in years" :key="value" :value="value">{{ value }}</option>
                </select>
                <button
                    type="button"
                    class="btn-icon flex-none"
                    :aria-label="t('datePicker.nextMonth')"
                    :disabled="noNext"
                    @click="showMonth(addMonths(focused, 1), true)"
                >
                    <i class="bi bi-chevron-right text-xs" aria-hidden="true" />
                </button>
            </div>

            <table
                ref="grid"
                role="grid"
                :aria-label="monthTitle"
                class="w-full table-fixed border-collapse"
                @keydown="move"
            >
                <thead>
                    <tr>
                        <th
                            v-for="name in weekdays"
                            :key="name.long"
                            scope="col"
                            :abbr="name.long"
                            class="pb-1 text-[11px] font-normal text-subtle capitalize"
                        >
                            {{ name.short }}
                        </th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="(week, row) in weeks" :key="row">
                        <td v-for="value in week" :key="value" class="p-0.5" :aria-selected="value === day">
                            <button
                                type="button"
                                :data-day="value"
                                :tabindex="value === focused ? 0 : -1"
                                :disabled="!allowed(value)"
                                :aria-label="full(value)"
                                :aria-current="value === now ? 'date' : undefined"
                                class="w-full h-9 rounded-field font-mono text-[13px] tabular focus-visible:outline-2 focus-visible:outline-accent"
                                :class="dayClass(value)"
                                @click="pick(value)"
                            >
                                {{ Number(value.slice(8)) }}
                            </button>
                        </td>
                    </tr>
                </tbody>
            </table>

            <div class="flex items-center justify-between gap-2 mt-2 pt-2 border-t border-line">
                <button
                    type="button"
                    class="link-accent text-[13px] disabled:opacity-40 disabled:cursor-not-allowed"
                    :disabled="!allowed(now)"
                    @click="pick(now)"
                >
                    {{ t('datePicker.today') }}
                </button>
                <button v-if="clearable && hasDay" type="button" class="link-accent text-[13px]" @click="clear">
                    {{ t('datePicker.clear') }}
                </button>
            </div>
        </div>
    </div>
</template>
