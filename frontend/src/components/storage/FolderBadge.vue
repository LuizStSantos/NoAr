<script setup lang="ts">
import { useI18n } from 'vue-i18n'

/** What a folder is for: commercials, idents, a live, or a series or film with a sheet. */
withDefaults(
    defineProps<{
        hasSheet?: boolean
        /** The sheet is a film's, not a series'. */
        movie?: boolean
        live?: boolean
        /** The folder that holds the lives, one subfolder each. */
        lives?: boolean
        commercial?: boolean
        ident?: boolean
    }>(),
    { hasSheet: false, movie: false, live: false, lives: false, commercial: false, ident: false },
)

const { t } = useI18n()
</script>

<template>
    <span
        v-if="commercial"
        class="text-[11px] text-after-clip border border-after-clip/50 rounded-md px-1.5 leading-4"
        :title="t('storage.commercial.badgeHint')"
    >
        {{ t('storage.commercial.badge') }}
    </span>
    <span
        v-else-if="ident"
        class="text-[11px] text-after-clip border border-after-clip/40 rounded-md px-1.5 leading-4"
        :title="t('storage.ident.badgeHint')"
    >
        {{ t('storage.ident.badge') }}
    </span>
    <span
        v-else-if="live || lives"
        class="text-[11px] text-live border border-live/50 rounded-md px-1.5 leading-4"
        :title="lives ? t('storage.live.livesHint') : t('storage.live.badgeHint')"
    >
        {{ t('storage.live.badge') }}
    </span>
    <span
        v-else-if="hasSheet"
        class="text-[11px] text-accent-text border border-accent/40 rounded-md px-1.5 leading-4"
        :title="t('storage.hasSheet')"
    >
        {{ movie ? t('storage.movieBadge') : t('storage.seriesBadge') }}
    </span>
</template>
