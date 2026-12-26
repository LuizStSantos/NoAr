import { computed, ref } from 'vue'

/** The narrowest and widest a side panel can be dragged to, in pixels. */
export const PANEL_MIN_WIDTH = 240
export const PANEL_MAX_WIDTH = 960

/** `width` rounded and kept between `min` and `max`. */
export function clampWidth(width: number, min = PANEL_MIN_WIDTH, max = PANEL_MAX_WIDTH): number {
    return Math.round(Math.min(Math.max(width, min), Math.max(min, max)))
}

function read(key: string): number | null {
    try {
        const value = Number(localStorage.getItem(key))

        return Number.isFinite(value) && value > 0 ? clampWidth(value) : null
    } catch {
        return null
    }
}

/**
 * The width the operator gave a side panel by dragging its edge, kept in the
 * browser under `key`. `null` is the page's own width for the panel.
 * `reserve` is what the rest of the row keeps beside it, in pixels.
 */
export function usePanelWidth(key: string, reserve: number) {
    const width = ref<number | null>(read(key))

    function set(value: number) {
        width.value = clampWidth(value)

        try {
            localStorage.setItem(key, String(width.value))
        } catch {
            // The width still applies until the page is closed.
        }
    }

    function reset() {
        width.value = null

        try {
            localStorage.removeItem(key)
        } catch {
            // Nothing was kept.
        }
    }

    /** The class and the CSS variables of the sized panel (see `.panel-sized`). */
    const panelClass = computed(() => (width.value === null ? '' : 'panel-sized'))
    const panelStyle = computed(() =>
        width.value === null ? {} : { '--panel-width': `${width.value}px`, '--panel-reserve': `${reserve}px` },
    )

    return { width, set, reset, reserve, panelClass, panelStyle }
}
