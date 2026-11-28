import { describe, expect, it } from 'vitest'

import { carriesScte35, encodeCount, kindOf, newExtraOutput } from '../extraOutputs'

describe('extra outputs', () => {
    it('name the kind the page shows', () => {
        expect(kindOf({ mode: 'stream', stream_type: 'rtmp' })).toBe('rtmp')
        expect(kindOf({ mode: 'hls', stream_type: 'rtmp' })).toBe('hls')
        expect(kindOf({ mode: 'sdi', stream_type: 'srt' })).toBe('sdi')
    })

    it('mark breaks only where MPEG-TS or HLS goes', () => {
        const stream = (stream_type: 'srt' | 'rtmp' | 'udp' | 'custom', stream_format = '') => ({
            mode: 'stream' as const,
            stream_type,
            stream_format,
        })

        expect(carriesScte35(stream('srt'))).toBe(true)
        expect(carriesScte35(stream('udp'))).toBe(true)
        expect(carriesScte35(stream('rtmp'))).toBe(false)
        expect(carriesScte35(stream('custom', 'mpegts'))).toBe(true)
        expect(carriesScte35(stream('custom', 'flv'))).toBe(false)
        expect(carriesScte35({ mode: 'hls', stream_type: 'srt', stream_format: '' })).toBe(true)
        expect(carriesScte35({ mode: 'ndi', stream_type: 'srt', stream_format: '' })).toBe(false)
    })

    it('start new ones with a name and an HLS folder nobody uses', () => {
        const first = newExtraOutput([])
        expect(first).toMatchObject({ id: 0, label: 'Output 1', hls_folder: 'hls-1', mode: 'stream', enabled: true })

        const second = newExtraOutput([first, { ...first, label: 'output 2', hls_folder: 'HLS-2' }])
        expect(second.label).toBe('Output 3')
        expect(second.hls_folder).toBe('hls-3')
    })

    it('count each encoding the channel runs', () => {
        const extra = (mode: 'hls' | 'stream' | 'ndi', own_encoding: boolean, hls_variants: string[] = []) => ({
            enabled: true,
            mode,
            own_encoding,
            hls_variants,
        })

        expect(encodeCount({ mode: 'stream', hls_variants: [] }, [])).toBe(1)
        // The main HLS output's two more renditions.
        expect(encodeCount({ mode: 'hls', hls_variants: ['a', 'b'] }, [])).toBe(3)
        // On the main encoding, NDI: nothing more; its own: one more.
        expect(
            encodeCount({ mode: 'stream', hls_variants: [] }, [
                extra('stream', false),
                extra('ndi', false),
                extra('stream', true),
            ]),
        ).toBe(2)
        // An extra HLS on the main encoding with one more rendition.
        expect(encodeCount({ mode: 'sdi', hls_variants: [] }, [extra('hls', false, ['480p'])])).toBe(2)
        // Switched off, it costs nothing.
        expect(encodeCount({ mode: 'stream', hls_variants: [] }, [{ ...extra('stream', true), enabled: false }])).toBe(
            1,
        )
        expect(encodeCount({ mode: 'desktop', hls_variants: [] }, [extra('stream', true)])).toBe(0)
    })
})
