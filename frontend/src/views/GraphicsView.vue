<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useHead } from '@unhead/vue'
import { RouterView, useRoute, useRouter } from 'vue-router'

import { useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'

/**
 * Channel graphics are managed from On air and Templates. Assigned models
 * open Composer; the guide icon has its own XMLTV page. The channel is the
 * one picked in the header, which every page follows.
 */
const PAGES = [
    { name: 'onair', icon: 'bi-record-circle', admins: false, group: 'main' },
    { name: 'templates', icon: 'bi-grid-1x2', admins: false, group: 'main' },
    { name: 'sources', icon: 'bi-table', admins: true, group: 'main' },
    { name: 'xmltv', icon: 'bi-image', admins: true, group: 'main' },
    { name: 'subtitles', icon: 'bi-badge-cc', admins: true, group: 'main' },
] as const

const GROUPS = ['main'] as const

type PageName = (typeof PAGES)[number]['name'] | 'composer'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const authStore = useAuth()
const configStore = useConfig()

const channelId = computed(() => configStore.channels[configStore.i]?.id)
const current = computed(() =>
    route.name === 'graphics-channel-editor'
        ? 'templates'
        : (String(route.name ?? '').replace('graphics-', '') as PageName),
)
const pages = computed(() =>
    PAGES.filter((page) => !page.admins || ['global_admin', 'channel_admin'].includes(authStore.role)),
)
const groupedPages = computed(() =>
    GROUPS.map((group) => ({ group, pages: pages.value.filter((page) => page.group === group) })).filter(
        (entry) => entry.pages.length,
    ),
)

useHead({
    title: computed(() => {
        const title =
            route.name === 'graphics-channel-editor'
                ? t('graphics.editor.title', {
                      name: t(`graphics.assigned.${route.params.kind}`),
                  })
                : t(`graphics.sections.${current.value}`)

        return `${title} · ${t('nav.graphics')}`
    }),
})

function link(name: PageName) {
    return { name: `graphics-${name}`, query: { channel: channelId.value } }
}

function selectPage(event: Event) {
    router.push(link((event.target as HTMLSelectElement).value as PageName))
}
</script>
<template>
    <div
        class="mx-auto px-4 sm:px-6 flex flex-wrap gap-6 items-start"
        :class="current === 'composer' ? 'max-w-[1920px] py-3' : 'max-w-[1440px] py-6'"
    >
        <aside
            v-if="current !== 'composer'"
            :aria-label="t('graphics.sectionsLabel')"
            class="flex-[1_1_240px] w-full lg:max-w-[280px] flex flex-col gap-4 lg:sticky lg:top-16"
        >
            <!-- The area's title; the list below marks the page that is open. -->
            <h1 class="m-0 text-xl font-semibold lg:px-2.5">{{ t('nav.graphics') }}</h1>

            <label class="field-label lg:hidden">
                {{ t('graphics.page') }}
                <select
                    class="field-input bg-base-100!"
                    :aria-label="t('graphics.page')"
                    :value="current"
                    @change="selectPage"
                >
                    <optgroup
                        v-for="entry in groupedPages"
                        :key="entry.group"
                        :label="t(`graphics.groups.${entry.group}`)"
                    >
                        <option v-for="page in entry.pages" :key="page.name" :value="page.name">
                            {{ t(`graphics.sections.${page.name}`) }}
                        </option>
                    </optgroup>
                </select>
            </label>

            <nav class="hidden lg:flex flex-col gap-0.5" :aria-label="t('nav.graphics')">
                <template v-for="entry in groupedPages" :key="entry.group">
                    <RouterLink
                        v-for="page in entry.pages"
                        :key="page.name"
                        :to="link(page.name)"
                        :aria-current="current === page.name ? 'page' : undefined"
                        class="flex items-center gap-2.5 px-2.5 py-2 rounded-field"
                        :class="
                            current === page.name
                                ? 'bg-base-300 text-base-content'
                                : 'text-muted hover:bg-raised hover:text-base-content'
                        "
                    >
                        <i class="bi" :class="page.icon" aria-hidden="true" />
                        <span class="flex-auto">{{ t(`graphics.sections.${page.name}`) }}</span>
                    </RouterLink>
                </template>
                <p class="m-0 mt-3 px-2.5 text-xs text-muted leading-relaxed">{{ t('graphics.marksHint') }}</p>
            </nav>
        </aside>

        <main class="flex-[999_1_640px] min-w-0 flex flex-col gap-4">
            <RouterView :key="channelId" />
        </main>
    </div>
</template>
