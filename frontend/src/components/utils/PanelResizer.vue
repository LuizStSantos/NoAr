<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'

import { PANEL_MAX_WIDTH, PANEL_MIN_WIDTH, clampWidth } from '@/composables/panelWidth'

/*
 * The edge of a side panel, between it and the rest of its row: drag it, or
 * use the arrow keys, to widen or narrow the panel; a double click gives the
 * page's own width back. It sits in the row's gap, right after the panel, and
 * shows on wide screens only, where the panel stands beside the rest.
 */
const props = defineProps<{
    /** The width set by the operator, or null for the page's own. */
    width: number | null
    /** What the rest of the row keeps beside the panel, in pixels. */
    reserve: number
    label: string
    hint: string
    /** The id of the panel. */
    controls?: string
}>()

const emit = defineEmits<{ resize: [width: number]; reset: [] }>()

const handle = ref<HTMLElement | null>(null)
const dragging = ref(false)
/** The panel's width and the widest it can be now, for assistive technology. */
const shown = ref(PANEL_MIN_WIDTH)
const widestShown = ref(PANEL_MAX_WIDTH)
let start = { x: 0, width: 0 }
let observer: ResizeObserver | null = null

function panel(): HTMLElement | null {
    const element = handle.value?.previousElementSibling

    return element instanceof HTMLElement ? element : null
}

function widest(): number {
    const row = handle.value?.parentElement?.clientWidth ?? PANEL_MAX_WIDTH

    return clampWidth(row - props.reserve)
}

function current(): number {
    return Math.round(panel()?.getBoundingClientRect().width ?? props.width ?? PANEL_MIN_WIDTH)
}

function measure() {
    shown.value = current()
    widestShown.value = widest()
}

function resize(width: number) {
    emit('resize', clampWidth(width, PANEL_MIN_WIDTH, widest()))
}

function pointerDown(event: PointerEvent) {
    if (event.button !== 0) {
        return
    }

    event.preventDefault()
    start = { x: event.clientX, width: current() }
    dragging.value = true
    handle.value?.setPointerCapture(event.pointerId)
}

function pointerMove(event: PointerEvent) {
    if (dragging.value) {
        resize(start.width + event.clientX - start.x)
    }
}

function pointerUp(event: PointerEvent) {
    dragging.value = false

    if (handle.value?.hasPointerCapture(event.pointerId)) {
        handle.value.releasePointerCapture(event.pointerId)
    }
}

function keydown(event: KeyboardEvent) {
    const step = event.shiftKey ? 80 : 20
    const target: Record<string, () => number> = {
        ArrowLeft: () => current() - step,
        ArrowRight: () => current() + step,
        Home: () => PANEL_MIN_WIDTH,
        End: () => widest(),
    }
    const width = target[event.key]

    if (width) {
        event.preventDefault()
        resize(width())
    }
}

onMounted(() => {
    measure()
    observer = new ResizeObserver(measure)

    for (const element of [panel(), handle.value?.parentElement]) {
        if (element) {
            observer.observe(element)
        }
    }
})

onBeforeUnmount(() => observer?.disconnect())
</script>

<template>
    <div
        ref="handle"
        role="separator"
        aria-orientation="vertical"
        tabindex="0"
        :aria-label="label"
        :aria-controls="controls"
        :aria-valuenow="shown"
        :aria-valuemin="PANEL_MIN_WIDTH"
        :aria-valuemax="widestShown"
        :title="hint"
        class="group relative hidden lg:flex justify-center items-start self-stretch shrink-0 w-4 -mx-4 cursor-col-resize touch-none select-none rounded-md outline-none focus-visible:outline-2 focus-visible:outline-accent"
        @pointerdown="pointerDown"
        @pointermove="pointerMove"
        @pointerup="pointerUp"
        @pointercancel="pointerUp"
        @lostpointercapture="dragging = false"
        @dblclick="emit('reset')"
        @keydown="keydown"
    >
        <span
            class="absolute inset-y-0 left-1/2 w-px -translate-x-1/2 transition-colors"
            :class="dragging ? 'bg-accent' : 'bg-transparent group-hover:bg-accent/50'"
            aria-hidden="true"
        />
        <span
            class="sticky top-1/2 mt-16 h-10 w-1.5 rounded-full transition-colors"
            :class="dragging ? 'bg-accent' : 'bg-line group-hover:bg-accent group-focus-visible:bg-accent'"
            aria-hidden="true"
        />
    </div>
</template>
