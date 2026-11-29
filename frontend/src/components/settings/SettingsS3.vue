<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { cloneDeep } from 'es-toolkit/object'

import SaveBar from '@/components/settings/SaveBar.vue'
import SectionCard from '@/components/settings/SectionCard.vue'
import ToggleRow from '@/components/settings/ToggleRow.vue'
import GenericModal from '@/components/utils/GenericModal.vue'
import { authFetch } from '@/composables/authFetch'
import { countChanges } from '@/composables/diff'
import { stringFormatter } from '@/composables/helper'
import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'
import { useIndex } from '@/stores/index'
import type { S3Settings, SyncStatus } from '@/types/storage_sync'

interface S3Storage {
    settings: S3Settings
    status: SyncStatus
}

const { t, locale } = useI18n()
const authStore = useAuth()
const configStore = useConfig()
const indexStore = useIndex()
const { fileSize } = stringFormatter()

const settings = ref<S3Settings | null>(null)
const saved = ref<S3Settings | null>(null)
const status = ref<SyncStatus | null>(null)
/** Typed only to change it: the saved one never comes back. */
const secret = ref('')
const saving = ref(false)
const testing = ref(false)
const testResult = ref('')
const askingDeletions = ref(false)
let poll: ReturnType<typeof setTimeout> | undefined

const channelId = computed(() => configStore.channels[configStore.i]?.id)
const changes = computed(() => countChanges(settings.value, saved.value) + (secret.value ? 1 : 0))
const report = computed(() => status.value?.report ?? null)
const held = computed(() => (report.value ? report.value.held_local + report.value.held_remote : 0))

function headers() {
    return { ...configStore.contentType, ...authStore.authHeader }
}

function when(millis: number | null | undefined): string {
    if (!millis) {
        return '—'
    }

    return new Date(millis).toLocaleString(locale.value, {
        day: '2-digit',
        month: '2-digit',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
    })
}

function apply(storage: S3Storage, keepForm = false) {
    status.value = storage.status

    if (!keepForm) {
        settings.value = storage.settings
        saved.value = cloneDeep(storage.settings)
        secret.value = ''
    }
}

async function load(keepForm = false) {
    clearTimeout(poll)

    if (!channelId.value) {
        return
    }

    try {
        apply(await authFetch<S3Storage>(`/api/storage/s3/${channelId.value}`), keepForm)
    } catch (e: any) {
        if (!keepForm) {
            indexStore.msgAlert('error', e?.data ?? t('settings.s3.loadFailed'), 4)
        }
    }

    // While a run copies files, its progress shows; otherwise now and then.
    poll = setTimeout(() => load(true), status.value?.running ? 1500 : 10_000)
}

watch(channelId, () => load(), { immediate: true })
onBeforeUnmount(() => clearTimeout(poll))

function body() {
    return JSON.stringify({ ...settings.value, secret_access_key: secret.value })
}

async function save() {
    if (!settings.value) {
        return
    }

    saving.value = true

    try {
        apply(
            await authFetch<S3Storage>(`/api/storage/s3/${channelId.value}`, {
                method: 'PUT',
                headers: headers(),
                body: body(),
            }),
        )
        testResult.value = ''
        indexStore.msgAlert('success', t('settings.saved'), 2)
        load(true)
    } catch (e: any) {
        indexStore.msgAlert('error', e?.data ?? t('settings.s3.saveFailed'), 6)
    } finally {
        saving.value = false
    }
}

function discard() {
    settings.value = cloneDeep(saved.value)
    secret.value = ''
}

async function test() {
    testing.value = true
    testResult.value = ''

    try {
        const result = await authFetch<{ objects: number; more: boolean }>(`/api/storage/s3/${channelId.value}/test`, {
            method: 'POST',
            headers: headers(),
            body: body(),
        })
        testResult.value = result.more
            ? t('settings.s3.testMore', { count: result.objects })
            : t('settings.s3.testFound', { count: result.objects }, result.objects)
    } catch (e: any) {
        indexStore.msgAlert('error', e?.data ?? String(e), 8)
    } finally {
        testing.value = false
    }
}

async function runNow(allowDeletions = false) {
    try {
        status.value = await authFetch<SyncStatus>(`/api/storage/s3/${channelId.value}/run`, {
            method: 'POST',
            headers: headers(),
            body: JSON.stringify({ allow_deletions: allowDeletions }),
        })
        indexStore.msgAlert('success', t('settings.s3.started'), 2)
        clearTimeout(poll)
        poll = setTimeout(() => load(true), 1000)
    } catch (e: any) {
        indexStore.msgAlert('error', e?.data ?? String(e), 5)
    }
}

function confirmDeletions(confirmed: boolean) {
    askingDeletions.value = false

    if (confirmed) {
        runNow(true)
    }
}
</script>
<template>
    <div>
        <h1 class="m-0 text-xl font-semibold">{{ t('settings.sections.s3') }}</h1>
        <p class="mt-1 mb-0 text-muted">{{ t('settings.s3.intro') }}</p>
    </div>

    <template v-if="settings">
        <SectionCard :title="t('settings.s3.bucket')" :description="t('settings.s3.bucketHint')">
            <ToggleRow
                v-model="settings.enabled"
                :label="t('settings.s3.enable')"
                :hint="t('settings.s3.enableHint')"
            />
            <div class="grid grid-cols-1 md:grid-cols-2 gap-3.5">
                <label class="field-label">
                    {{ t('settings.s3.endpoint') }}
                    <input
                        v-model.trim="settings.endpoint"
                        class="field-input font-mono text-[13px]"
                        placeholder="https://s3.example.com"
                        spellcheck="false"
                    />
                    <span class="field-hint">{{ t('settings.s3.endpointHint') }}</span>
                </label>
                <label class="field-label">
                    {{ t('settings.s3.region') }}
                    <input
                        v-model.trim="settings.region"
                        class="field-input font-mono text-[13px]"
                        placeholder="us-east-1"
                        spellcheck="false"
                    />
                    <span class="field-hint">{{ t('settings.s3.regionHint') }}</span>
                </label>
                <label class="field-label">
                    {{ t('settings.s3.bucketName') }}
                    <input
                        v-model.trim="settings.bucket"
                        class="field-input font-mono text-[13px]"
                        spellcheck="false"
                    />
                </label>
                <label class="field-label">
                    {{ t('settings.s3.prefix') }}
                    <input
                        v-model.trim="settings.prefix"
                        class="field-input font-mono text-[13px]"
                        :placeholder="t('settings.s3.prefixPlaceholder')"
                        spellcheck="false"
                    />
                    <span class="field-hint">{{ t('settings.s3.prefixHint') }}</span>
                </label>
                <label class="field-label">
                    {{ t('settings.s3.accessKey') }}
                    <input
                        v-model.trim="settings.access_key_id"
                        class="field-input font-mono text-[13px]"
                        autocomplete="off"
                        spellcheck="false"
                    />
                </label>
                <label class="field-label">
                    {{ t('settings.s3.secretKey') }}
                    <input
                        v-model="secret"
                        type="password"
                        class="field-input"
                        autocomplete="new-password"
                        :placeholder="settings.has_secret ? t('settings.s3.secretSet') : ''"
                    />
                </label>
                <label class="field-label">
                    {{ t('settings.s3.interval') }}
                    <input
                        v-model.number="settings.interval_minutes"
                        type="number"
                        min="1"
                        max="1440"
                        class="field-input font-mono w-32"
                    />
                </label>
            </div>
            <ToggleRow
                v-model="settings.path_style"
                :label="t('settings.s3.pathStyle')"
                :hint="t('settings.s3.pathStyleHint')"
            />
            <div class="flex flex-wrap items-center gap-3">
                <button class="btn-quiet" :disabled="testing || !settings.bucket" @click="test">
                    <span v-if="testing" class="loading loading-spinner loading-xs" />{{ t('settings.s3.test') }}
                </button>
                <span v-if="testResult" class="text-[13px] text-accent-text" role="status">
                    <i class="bi bi-check-circle me-1" aria-hidden="true" />{{ testResult }}
                </span>
            </div>
        </SectionCard>

        <SectionCard :title="t('settings.s3.sync')">
            <template #aside>
                <button
                    class="btn-quiet"
                    :disabled="!status?.enabled || status?.running || changes > 0"
                    :title="changes > 0 ? t('settings.s3.saveFirst') : ''"
                    @click="runNow()"
                >
                    <i class="bi bi-arrow-repeat" aria-hidden="true" />{{ t('settings.s3.runNow') }}
                </button>
            </template>
            <p v-if="!status?.enabled" class="m-0 text-muted">{{ t('settings.s3.off') }}</p>
            <template v-else>
                <dl class="m-0 grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-1.5 text-[14px]" aria-live="polite">
                    <dt class="text-muted">{{ t('settings.s3.state') }}</dt>
                    <dd class="m-0">
                        <template v-if="status.running">
                            <span class="loading loading-spinner loading-xs me-1" />{{ t('settings.s3.running') }}
                            <span v-if="status.current" class="font-mono text-[13px] break-all">
                                · {{ status.current }}</span
                            >
                        </template>
                        <template v-else>{{ t('settings.s3.idle') }}</template>
                    </dd>
                    <dt class="text-muted">{{ t('settings.s3.lastRun') }}</dt>
                    <dd class="m-0">{{ when(status.last_finished) }}</dd>
                    <dt class="text-muted">{{ t('settings.s3.nextRun') }}</dt>
                    <dd class="m-0">{{ status.running ? '—' : when(status.next_run) }}</dd>
                    <template v-if="report">
                        <dt class="text-muted">{{ t('settings.s3.lastResult') }}</dt>
                        <dd class="m-0">
                            {{
                                t('settings.s3.result', {
                                    up: report.uploaded,
                                    down: report.downloaded,
                                    deletedHere: report.deleted_local,
                                    deletedThere: report.deleted_remote,
                                    files: report.files,
                                })
                            }}
                            <span v-if="report.bytes_up + report.bytes_down" class="text-muted">
                                · ↑ {{ fileSize(report.bytes_up) || '0 B' }} ↓
                                {{ fileSize(report.bytes_down) || '0 B' }}
                            </span>
                            <span v-if="report.conflicts" class="text-muted">
                                · {{ t('settings.s3.conflicts', report.conflicts) }}
                            </span>
                        </dd>
                    </template>
                </dl>
                <p v-if="status.error" class="m-0 text-on-air-text text-[14px]" role="alert">
                    <i class="bi bi-exclamation-circle me-1" aria-hidden="true" />{{ status.error }}
                </p>
                <div
                    v-if="held"
                    class="flex flex-wrap items-center gap-3 rounded-field border border-warning/50 bg-warning/10 px-3.5 py-2.5"
                    role="alert"
                >
                    <span class="flex-[1_1_320px] text-[14px]">
                        <i class="bi bi-shield-exclamation me-1" aria-hidden="true" />{{
                            t('settings.s3.held', { here: report?.held_local ?? 0, there: report?.held_remote ?? 0 })
                        }}
                    </span>
                    <button class="btn-quiet" :disabled="status.running" @click="askingDeletions = true">
                        {{ t('settings.s3.applyDeletions') }}
                    </button>
                </div>
                <details v-if="report?.failures">
                    <summary class="cursor-pointer text-[14px] text-on-air-text">
                        {{ t('settings.s3.failures', report.failures) }}
                    </summary>
                    <ul class="mt-2 mb-0 ps-5 font-mono text-[12px] break-all">
                        <li v-for="failure in report.failed" :key="failure">{{ failure }}</li>
                    </ul>
                </details>
            </template>
        </SectionCard>

        <SectionCard :title="t('settings.s3.how')">
            <ul class="m-0 ps-5 flex flex-col gap-1.5 text-[14px] text-base-content/85">
                <li>{{ t('settings.s3.howLocal') }}</li>
                <li>{{ t('settings.s3.howBoth') }}</li>
                <li>{{ t('settings.s3.howSafe') }}</li>
            </ul>
        </SectionCard>

        <SaveBar :changes="changes" :saving="saving" @save="save" @discard="discard" />
    </template>

    <GenericModal
        :show="askingDeletions"
        :title="t('settings.s3.applyDeletionsTitle')"
        :ok-label="t('settings.s3.applyDeletions')"
        danger
        :modal-action="confirmDeletions"
    >
        <p class="m-0 max-w-sm">
            {{
                t('settings.s3.applyDeletionsText', { here: report?.held_local ?? 0, there: report?.held_remote ?? 0 })
            }}
        </p>
    </GenericModal>
</template>
