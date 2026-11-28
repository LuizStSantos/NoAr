<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'

import KeyValueEditor from '@/components/settings/KeyValueEditor.vue'
import SectionCard from '@/components/settings/SectionCard.vue'
import UnitInput from '@/components/settings/UnitInput.vue'
import { useCodecLabels } from '@/composables/codecs'
import {
    MAX_EXTRA_OUTPUTS,
    STREAM_KINDS,
    carriesScte35,
    encodeCount,
    kindOf,
    newExtraOutput,
    type ExtraKind,
} from '@/composables/extraOutputs'
import { parseDeckLink, videoModeLabel } from '@/composables/videoModes'
import { useConfig } from '@/stores/config'
import type { ExtraOutput } from '@/types/playout_config'

const props = defineProps<{
    /** DeckLink outputs found on the server. */
    sdiOutputs: { number: string; name: string }[]
    sdiModes: string[]
    resolutions: number[][]
}>()

const { t } = useI18n()
const { codecLabel, settingLabel } = useCodecLabels()
const configStore = useConfig()

const KINDS: ExtraKind[] = ['hls', 'srt', 'rtmp', 'udp', 'custom', 'ndi', 'sdi']

const extras = computed<ExtraOutput[]>(() => configStore.playout.extra_outputs)
const main = computed(() => configStore.playout.output)
const breaksOn = computed(() => configStore.playout.scte35?.enable)
const encodes = computed(() => encodeCount(main.value, extras.value))
/** Which outputs show their advanced settings, by position. */
const advanced = ref<Set<number>>(new Set())

function add() {
    extras.value.push(newExtraOutput(extras.value))
}

function remove(index: number) {
    extras.value.splice(index, 1)
    advanced.value = new Set()
}

function setKind(extra: ExtraOutput, kind: ExtraKind) {
    const before = kindOf(extra)

    if (STREAM_KINDS.includes(kind)) {
        extra.mode = 'stream'
        extra.stream_type = kind as ExtraOutput['stream_type']
    } else {
        extra.mode = kind as ExtraOutput['mode']
        extra.own_encoding = false
    }

    // An address does not carry over between kinds that read it differently.
    if (before !== kind && !(STREAM_KINDS.includes(before) && STREAM_KINDS.includes(kind))) {
        extra.stream_url =
            kind === 'ndi' ? `NoAr ${extra.label}`.trim() : kind === 'sdi' ? 'decklink://1?mode=1080i5994' : ''
    }
    if (kind === 'hls' && !extra.hls_folder) {
        extra.hls_folder = newExtraOutput(extras.value).hls_folder
    }
    if (!carriesScte35(extra)) {
        extra.scte35 = false
    }
}

function codecs(extra: ExtraOutput): OutputCodecOptions {
    const kind = kindOf(extra)
    const codecs = configStore.outputCodecs as unknown as Record<string, OutputCodecOptions>

    return codecs[kind === 'hls' ? 'hls' : kind] ?? { video: [], audio: [] }
}

/** Its own encoding starts from the main output's. */
function setOwnEncoding(extra: ExtraOutput, own: boolean) {
    extra.own_encoding = own

    if (own) {
        Object.assign(extra, {
            width: main.value.width,
            height: main.value.height,
            video_codec: main.value.video_codec,
            video_options: { ...main.value.video_options },
            audio_codec: main.value.audio_codec,
            audio_options: { ...main.value.audio_options },
            audio_bitrate: main.value.audio_bitrate,
            audio_sample_rate: main.value.audio_sample_rate,
        })
    }
}

function videoSettings(extra: ExtraOutput): EncoderSetting[] {
    return codecs(extra).video.find((codec) => codec.name === extra.video_codec)?.settings ?? []
}

function setVideoCodec(extra: ExtraOutput, name: string) {
    extra.video_codec = name
    const options: Record<string, string> = {}

    for (const setting of videoSettings(extra)) {
        options[setting.key] = setting.default
    }
    extra.video_options = options
}

function resolution(extra: ExtraOutput): string {
    return `${extra.width}x${extra.height}`
}

function setResolution(extra: ExtraOutput, value: string) {
    const [width, height] = value.split('x').map(Number)
    extra.width = width ?? extra.width
    extra.height = height ?? extra.height
}

function sdiDevice(extra: ExtraOutput): string {
    return parseDeckLink(extra.stream_url).device
}

function sdiMode(extra: ExtraOutput): string {
    return parseDeckLink(extra.stream_url).mode
}

function setSdi(extra: ExtraOutput, device: string, mode: string) {
    extra.stream_url = `decklink://${device}?mode=${mode}`
}

function variantsText(extra: ExtraOutput): string {
    return extra.hls_variants.join('\n')
}

function setVariants(extra: ExtraOutput, text: string) {
    extra.hls_variants = text
        .split(/[\n;]/)
        .map((line) => line.trim())
        .filter(Boolean)
}

function playerUrl(extra: ExtraOutput): string {
    const channel = configStore.channels[configStore.i]

    return `${window.location.protocol}//${window.location.host}/public/${channel?.id}/${extra.hls_folder || '…'}/${
        extra.hls_variants.length ? 'master' : extra.hls_playlist_name || 'stream'
    }.m3u8`
}

function toggleAdvanced(index: number) {
    const open = new Set(advanced.value)

    if (open.has(index)) {
        open.delete(index)
    } else {
        open.add(index)
    }
    advanced.value = open
}

function urlPlaceholder(kind: ExtraKind): string {
    return (
        (
            {
                srt: 'srt://host:9000?streamid=…',
                rtmp: 'rtmp://host/app/key',
                udp: 'udp://239.0.0.1:1234?pkt_size=1316',
            } as Record<string, string>
        )[kind] ?? 'tcp://host:9000'
    )
}
</script>
<template>
    <SectionCard :title="t('settings.output.extra.title')" :description="t('settings.output.extra.intro')">
        <p v-if="main.mode === 'desktop'" class="m-0 text-[13px] text-muted">
            {{ t('settings.output.extra.notWithDesktop') }}
        </p>
        <template v-else>
            <ul v-if="extras.length" class="list-none m-0 p-0 flex flex-col gap-3">
                <li
                    v-for="(extra, index) in extras"
                    :key="extra.id || `new-${index}`"
                    class="border border-line rounded-box p-3.5 flex flex-col gap-3.5"
                    :aria-label="extra.label || t('settings.output.extra.unnamed')"
                >
                    <div class="flex flex-wrap items-end gap-3">
                        <label class="field-label flex-[1_1_200px]">
                            {{ t('settings.output.extra.name') }}
                            <input v-model="extra.label" class="field-input" maxlength="64" />
                        </label>
                        <label class="field-label flex-[1_1_160px]">
                            {{ t('settings.output.extra.kind') }}
                            <select
                                class="field-input"
                                :value="kindOf(extra)"
                                @change="setKind(extra, ($event.target as HTMLSelectElement).value as ExtraKind)"
                            >
                                <option v-for="kind in KINDS" :key="kind" :value="kind">
                                    {{ t(`settings.output.extra.kinds.${kind}`) }}
                                </option>
                            </select>
                        </label>
                        <label class="flex items-center gap-2 min-h-10 cursor-pointer">
                            <input v-model="extra.enabled" type="checkbox" role="switch" class="toggle toggle-accent" />
                            {{ t('settings.output.extra.enabled') }}
                        </label>
                        <button
                            class="btn-icon"
                            :aria-label="t('settings.output.extra.remove', { name: extra.label })"
                            @click="remove(index)"
                        >
                            <i class="bi bi-trash3" aria-hidden="true" />
                        </button>
                    </div>

                    <div
                        v-if="extra.mode === 'stream'"
                        class="grid grid-cols-1 md:grid-cols-[minmax(0,1fr)_auto] gap-3.5"
                    >
                        <label class="field-label">
                            {{ t('settings.output.streamUrl') }}
                            <input
                                v-model.trim="extra.stream_url"
                                class="field-input font-mono"
                                spellcheck="false"
                                :placeholder="urlPlaceholder(kindOf(extra))"
                            />
                        </label>
                        <label v-if="extra.stream_type === 'custom'" class="field-label">
                            {{ t('settings.output.format') }}
                            <input
                                v-model.trim="extra.stream_format"
                                class="field-input font-mono"
                                placeholder="mpegts"
                            />
                        </label>
                    </div>

                    <template v-if="extra.mode === 'hls'">
                        <div class="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-3.5">
                            <label class="field-label">
                                {{ t('settings.output.extra.folder') }}
                                <input
                                    v-model.trim="extra.hls_folder"
                                    class="field-input font-mono"
                                    spellcheck="false"
                                />
                            </label>
                            <label class="field-label">
                                {{ t('settings.output.playlistName') }}
                                <input
                                    v-model.trim="extra.hls_playlist_name"
                                    class="field-input font-mono"
                                    spellcheck="false"
                                />
                            </label>
                            <label class="field-label">
                                {{ t('settings.output.segmentDuration') }}
                                <UnitInput v-model.number="extra.hls_segment_duration" unit="s" type="number" min="1" />
                            </label>
                            <label class="field-label">
                                {{ t('settings.output.listSize') }}
                                <input
                                    v-model.number="extra.hls_list_size"
                                    type="number"
                                    min="0"
                                    class="field-input font-mono"
                                />
                            </label>
                        </div>
                        <label class="field-label">
                            {{ t('settings.output.extra.renditions') }}
                            <textarea
                                class="field-input font-mono text-[13px] min-h-16 py-2"
                                spellcheck="false"
                                placeholder="480p:854x480:1000k:96k"
                                :value="variantsText(extra)"
                                @change="setVariants(extra, ($event.target as HTMLTextAreaElement).value)"
                            />
                            <span class="field-hint">{{ t('settings.output.extra.renditionsHint') }}</span>
                        </label>
                        <p class="m-0 text-[13px] text-muted">
                            {{ t('settings.output.extra.hlsAddress') }}
                            <span class="font-mono break-all">{{ playerUrl(extra) }}</span>
                        </p>
                    </template>

                    <label v-if="extra.mode === 'ndi'" class="field-label">
                        {{ t('settings.output.ndiName') }}
                        <input v-model.trim="extra.stream_url" class="field-input" spellcheck="false" maxlength="128" />
                    </label>

                    <div v-if="extra.mode === 'sdi'" class="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
                        <label class="field-label">
                            {{ t('settings.output.sdiDevice') }}
                            <select
                                class="field-input"
                                :value="sdiDevice(extra)"
                                @change="setSdi(extra, ($event.target as HTMLSelectElement).value, sdiMode(extra))"
                            >
                                <option v-for="card in props.sdiOutputs" :key="card.number" :value="card.number">
                                    {{ card.number }} — {{ card.name }}
                                </option>
                                <option
                                    v-if="!props.sdiOutputs.some((card) => card.number === sdiDevice(extra))"
                                    :value="sdiDevice(extra)"
                                >
                                    {{ t('settings.output.sdiDeviceNumber', { number: sdiDevice(extra) }) }}
                                </option>
                            </select>
                        </label>
                        <label class="field-label">
                            {{ t('settings.output.sdiMode') }}
                            <select
                                class="field-input"
                                :value="sdiMode(extra)"
                                @change="setSdi(extra, sdiDevice(extra), ($event.target as HTMLSelectElement).value)"
                            >
                                <option
                                    v-for="mode in new Set([...props.sdiModes, sdiMode(extra)])"
                                    :key="mode"
                                    :value="mode"
                                >
                                    {{ videoModeLabel(mode) }}
                                </option>
                            </select>
                            <span class="field-hint">{{ t('settings.output.extra.sdiHint') }}</span>
                        </label>
                    </div>

                    <label v-if="carriesScte35(extra)" class="flex items-center gap-3 min-h-10 cursor-pointer">
                        <input v-model="extra.scte35" type="checkbox" role="switch" class="toggle toggle-accent" />
                        <span>
                            {{ t('settings.output.extra.scte35') }}
                            <span v-if="extra.scte35 && !breaksOn" class="block text-[13px] text-muted">
                                {{ t('settings.output.extra.scte35Off') }}
                            </span>
                        </span>
                    </label>

                    <fieldset
                        v-if="extra.mode === 'hls' || extra.mode === 'stream'"
                        class="border-0 p-0 m-0 flex flex-col gap-3"
                    >
                        <legend class="text-xs text-muted mb-1.5">{{ t('settings.output.extra.encoding') }}</legend>
                        <div class="flex flex-wrap gap-x-5 gap-y-1">
                            <label class="flex items-center gap-2 min-h-10 cursor-pointer">
                                <input
                                    type="radio"
                                    class="radio radio-sm radio-accent"
                                    :name="`extra-encoding-${index}`"
                                    :checked="!extra.own_encoding"
                                    @change="setOwnEncoding(extra, false)"
                                />
                                {{ t('settings.output.extra.sameEncoding') }}
                            </label>
                            <label class="flex items-center gap-2 min-h-10 cursor-pointer">
                                <input
                                    type="radio"
                                    class="radio radio-sm radio-accent"
                                    :name="`extra-encoding-${index}`"
                                    :checked="extra.own_encoding"
                                    @change="setOwnEncoding(extra, true)"
                                />
                                {{ t('settings.output.extra.ownEncoding') }}
                            </label>
                        </div>
                        <div v-if="extra.own_encoding" class="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-3.5">
                            <label class="field-label">
                                {{ t('settings.output.resolution') }}
                                <select
                                    class="field-input"
                                    :value="resolution(extra)"
                                    @change="setResolution(extra, ($event.target as HTMLSelectElement).value)"
                                >
                                    <option
                                        v-for="size in new Set([
                                            ...props.resolutions.map(([w, h]) => `${w}x${h}`),
                                            resolution(extra),
                                        ])"
                                        :key="size"
                                        :value="size"
                                    >
                                        {{ size.replace('x', ' × ') }}
                                    </option>
                                </select>
                            </label>
                            <label class="field-label">
                                {{ t('settings.output.encoder') }}
                                <select
                                    class="field-input"
                                    :value="extra.video_codec"
                                    @change="setVideoCodec(extra, ($event.target as HTMLSelectElement).value)"
                                >
                                    <option v-for="codec in codecs(extra).video" :key="codec.name" :value="codec.name">
                                        {{ codecLabel(codec) }}
                                    </option>
                                </select>
                            </label>
                            <template v-for="setting in videoSettings(extra)" :key="setting.key">
                                <label
                                    v-if="
                                        !setting.visible_when ||
                                        extra.video_options[setting.visible_when.key] === setting.visible_when.value
                                    "
                                    class="field-label"
                                >
                                    {{ settingLabel(setting) }}
                                    <select
                                        v-if="setting.kind === 'select'"
                                        v-model="extra.video_options[setting.key]"
                                        class="field-input"
                                    >
                                        <option
                                            v-for="choice in setting.choices"
                                            :key="choice.value"
                                            :value="choice.value"
                                        >
                                            {{ choice.label }}
                                        </option>
                                    </select>
                                    <input
                                        v-else
                                        v-model="extra.video_options[setting.key]"
                                        type="number"
                                        class="field-input font-mono"
                                        :min="setting.minimum ?? undefined"
                                        :max="setting.maximum ?? undefined"
                                    />
                                </label>
                            </template>
                            <label class="field-label">
                                {{ t('settings.output.extra.audioEncoder') }}
                                <select
                                    v-model="extra.audio_codec"
                                    class="field-input"
                                    @change="extra.audio_options = {}"
                                >
                                    <option v-for="codec in codecs(extra).audio" :key="codec.name" :value="codec.name">
                                        {{ codecLabel(codec) }}
                                    </option>
                                </select>
                            </label>
                            <label class="field-label">
                                {{ t('settings.output.bitrate') }}
                                <UnitInput v-model.number="extra.audio_bitrate" unit="kb/s" type="number" min="16" />
                            </label>
                        </div>
                    </fieldset>

                    <div v-if="extra.mode === 'hls' || extra.mode === 'stream'" class="flex flex-col gap-3">
                        <button
                            class="flex items-center gap-2 bg-transparent border-0 p-0 min-h-8 cursor-pointer text-[13px] text-left"
                            :aria-expanded="advanced.has(index)"
                            @click="toggleAdvanced(index)"
                        >
                            <i
                                class="bi text-xs"
                                :class="advanced.has(index) ? 'bi-chevron-down' : 'bi-chevron-right'"
                                aria-hidden="true"
                            />
                            {{ t('settings.output.advanced') }}
                        </button>
                        <div v-if="advanced.has(index)" class="grid grid-cols-1 lg:grid-cols-2 gap-5">
                            <KeyValueEditor
                                v-if="extra.mode === 'stream'"
                                v-model="extra.protocol_options"
                                :label="t('config.protocolOptions')"
                                :hint="t('config.protocolOptionsHelp')"
                            />
                            <KeyValueEditor
                                v-model="extra.muxer_options"
                                :label="t('config.muxerOptions')"
                                :hint="t('config.muxerOptionsHelp')"
                            />
                            <KeyValueEditor
                                v-model="extra.metadata_options"
                                :label="t('config.outputMetadata')"
                                :hint="t('config.outputMetadataHelp')"
                            />
                        </div>
                    </div>
                </li>
            </ul>
            <p v-else class="m-0 text-[13px] text-muted">{{ t('settings.output.extra.none') }}</p>
            <div class="flex flex-wrap items-center gap-x-5 gap-y-2">
                <button
                    class="link-accent self-start min-h-8"
                    :disabled="extras.length >= MAX_EXTRA_OUTPUTS"
                    @click="add"
                >
                    <span aria-hidden="true">+</span> {{ t('settings.output.extra.add') }}
                </button>
                <span class="text-[13px] text-muted" role="status">
                    {{ t('settings.output.extra.encodes', { n: encodes }, encodes) }}
                </span>
            </div>
        </template>
    </SectionCard>
</template>
