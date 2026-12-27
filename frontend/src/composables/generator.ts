/** How the clips of a day or block follow each other. */
export type GeneratorOrder = 'name' | 'shuffled' | 'newest'

export const GENERATOR_ORDERS: GeneratorOrder[] = ['name', 'shuffled', 'newest']

/** A block of the day, as the generator dialog keeps it. */
export interface GeneratorBlock {
    /** `HH:MM:SS` */
    start: string
    /** `HH:MM:SS` */
    duration: string
    order: GeneratorOrder
    /** Folders, video files or programs (storage paths). */
    paths: string[]
    /** Idents (folders or files) put before each programme, in turn. */
    idents: string[]
    /** Folders of `paths` that give only their newest video or program. */
    latest: string[]
}

/** The dialog's last setup, opened again on the next day. */
export interface GeneratorSetup {
    mode: 'folders' | 'blocks'
    /** Shuffled, episodes of the same programme do not follow each other. */
    apart: boolean
    folders: { paths: string[]; whole: boolean; order: GeneratorOrder; idents: string[]; latest: string[] }
    blocks: GeneratorBlock[]
}

/** The `shuffle` and `newest` flags the API takes for `order`. */
export function orderFlags(order: GeneratorOrder): { shuffle: boolean; newest: boolean } {
    return { shuffle: order === 'shuffled', newest: order === 'newest' }
}

/** What a picked storage path is, by its name. */
export function sourceKind(path: string): 'folder' | 'file' | 'program' {
    const name = path.split('/').pop() ?? ''
    const extension = name.includes('.') ? (name.split('.').pop() ?? '') : ''

    if (extension.toLowerCase() === 'program') {
        return 'program'
    }

    // "Season.01" or "Vol.2" stay folders: an extension has a letter.
    return /^(?=.*[a-z])[a-z0-9]{2,5}$/i.test(extension) ? 'file' : 'folder'
}

function strings(value: unknown): string[] {
    return Array.isArray(value) ? value.filter((item): item is string => typeof item === 'string') : []
}

/** The `latest` paths that are still among `paths`. */
function among(value: unknown, paths: string[]): string[] {
    return strings(value).filter((path) => paths.includes(path))
}

function order(value: unknown): GeneratorOrder {
    return GENERATOR_ORDERS.includes(value as GeneratorOrder) ? (value as GeneratorOrder) : 'name'
}

function clock(value: unknown, fallback: string): string {
    return typeof value === 'string' && /^\d{1,2}:\d{2}:\d{2}$/.test(value) ? value : fallback
}

/** A kept setup, or null when it cannot be read. */
export function parseSetup(text: string | null): GeneratorSetup | null {
    if (!text) {
        return null
    }

    try {
        const value = JSON.parse(text)
        const folders = value?.folders ?? {}
        const blocks: unknown[] = Array.isArray(value?.blocks) ? value.blocks : []
        const paths = strings(folders.paths)

        return {
            mode: value?.mode === 'blocks' ? 'blocks' : 'folders',
            apart: value?.apart !== false,
            folders: {
                paths,
                whole: folders.whole === true,
                order: order(folders.order),
                idents: strings(folders.idents),
                latest: among(folders.latest, paths),
            },
            blocks: blocks
                .filter((block): block is Record<string, unknown> => typeof block === 'object' && block !== null)
                .map((block) => {
                    const paths = strings(block.paths)

                    return {
                        start: clock(block.start, '00:00:00'),
                        duration: clock(block.duration, '02:00:00'),
                        order: order(block.order),
                        paths,
                        idents: strings(block.idents),
                        latest: among(block.latest, paths),
                    }
                }),
        }
    } catch {
        return null
    }
}

function setupKey(channelId: number): string {
    return `generator-setup-${channelId}`
}

export function readSetup(channelId: number): GeneratorSetup | null {
    try {
        return parseSetup(localStorage.getItem(setupKey(channelId)))
    } catch {
        return null
    }
}

export function saveSetup(channelId: number, setup: GeneratorSetup) {
    try {
        localStorage.setItem(setupKey(channelId), JSON.stringify(setup))
    } catch {
        // Not kept; the dialog opens empty next time.
    }
}
