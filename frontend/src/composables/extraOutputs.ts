/**
 * Outputs that carry the program next to the main one (Settings › Output).
 * The server checks them again on save; this only shapes the page.
 */
import type { ExtraOutput, Output } from '@/types/playout_config'

/** The most extra outputs a channel can have; the server refuses more. */
export const MAX_EXTRA_OUTPUTS = 8

/** What the page offers: HLS, the stream protocols, NDI and DeckLink. */
export type ExtraKind = 'hls' | 'srt' | 'rtmp' | 'udp' | 'custom' | 'ndi' | 'sdi'

export const STREAM_KINDS: ExtraKind[] = ['srt', 'rtmp', 'udp', 'custom']

export function kindOf(extra: Pick<ExtraOutput, 'mode' | 'stream_type'>): ExtraKind {
    return extra.mode === 'stream' ? extra.stream_type : (extra.mode as ExtraKind)
}

/** SCTE-35 travels in MPEG-TS (SRT, UDP, a custom `mpegts` address) and HLS. */
export function carriesScte35(extra: Pick<ExtraOutput, 'mode' | 'stream_type' | 'stream_format'>): boolean {
    switch (kindOf(extra)) {
        case 'hls':
        case 'srt':
        case 'udp':
            return true
        case 'custom':
            return extra.stream_format.trim() === 'mpegts'
        default:
            return false
    }
}

function firstFree(prefix: string, taken: Set<string>): string {
    for (let number = 1; ; number++) {
        const name = `${prefix}${number}`

        if (!taken.has(name.toLowerCase())) {
            return name
        }
    }
}

/** A new SRT output, with a name and an HLS folder no other one uses. */
export function newExtraOutput(existing: ExtraOutput[]): ExtraOutput {
    const labels = new Set(existing.map((extra) => extra.label.trim().toLowerCase()))
    const folders = new Set(['live', ...existing.map((extra) => extra.hls_folder.trim().toLowerCase())])

    return {
        id: 0,
        label: firstFree('Output ', labels),
        enabled: true,
        mode: 'stream',
        stream_url: '',
        stream_type: 'srt',
        stream_format: '',
        hls_folder: firstFree('hls-', folders),
        hls_playlist_name: 'stream',
        hls_segment_duration: 6,
        hls_list_size: 600,
        hls_variants: [],
        own_encoding: false,
        width: 1280,
        height: 720,
        video_codec: 'libx264',
        video_options: {},
        audio_codec: 'aac',
        audio_options: {},
        audio_bitrate: 128,
        audio_sample_rate: 48000,
        protocol_options: {},
        muxer_options: {},
        metadata_options: {},
        scte35: false,
    }
}

/**
 * How many times the channel encodes the program: the main output once
 * (NDI and SDI too, for the Player preview) and each of its renditions,
 * plus each extra output with its own encoding and each extra rendition.
 * An extra output on the main encoding, NDI and DeckLink cost none.
 */
export function encodeCount(
    main: Pick<Output, 'mode' | 'hls_variants'>,
    extras: Pick<ExtraOutput, 'enabled' | 'mode' | 'own_encoding' | 'hls_variants'>[],
): number {
    if (main.mode === 'desktop') {
        return 0
    }

    let count = 1 + (main.mode === 'hls' ? main.hls_variants.length : 0)

    for (const extra of extras) {
        if (!extra.enabled || (extra.mode !== 'hls' && extra.mode !== 'stream')) {
            continue
        }
        count += (extra.own_encoding ? 1 : 0) + (extra.mode === 'hls' ? extra.hls_variants.length : 0)
    }

    return count
}
