import { createRouter, createWebHistory } from 'vue-router'
// import { i18n } from '../i18n'
import HomeView from '@/views/HomeView.vue'
import LoginView from '@/views/LoginView.vue'
import { confirmEditorNavigation } from '@/composables/editorNavigation'

import { pageAreas, useAuth } from '@/stores/auth'
import { useConfig } from '@/stores/config'

const ALL = ['global_admin', 'channel_admin', 'user']
const ADMINS = ['global_admin', 'channel_admin']

const router = createRouter({
    history: createWebHistory(import.meta.env.BASE_URL),
    // A new page starts at the top, so a short page does not open half
    // scrolled after a long one. Back and forward restore the old position,
    // and query-only changes (like switching the channel) keep it.
    scrollBehavior(to, from, savedPosition) {
        if (savedPosition) {
            return savedPosition
        }

        if (to.path === from.path) {
            return false
        }

        return { top: 0 }
    },
    routes: [
        {
            path: '/login',
            name: 'login',
            component: LoginView,
            meta: { public: true, showHeader: false },
        },
        {
            path: '/',
            name: 'home',
            component: HomeView,
            meta: { showHeader: true },
        },
        {
            path: '/verification',
            name: 'verification',
            component: () => import('@/views/VerificationView.vue'),
            meta: { public: true, showHeader: false },
        },
        {
            path: '/init',
            name: 'init',
            component: () => import('@/views/InitView.vue'),
            meta: { public: true, showHeader: false },
        },
        {
            path: '/player',
            name: 'player',
            component: () => import('@/views/PlayerView.vue'),
            // The Player also builds the day's playlist: either area opens it.
            meta: { showHeader: true, area: ['player', 'playlist'] },
        },
        {
            // The playlist moved into the Player; old links and bookmarks open it.
            path: '/playlist',
            name: 'playlist',
            redirect: (to) => ({ path: '/player', query: to.query, hash: to.hash }),
        },
        {
            path: '/graphics',
            name: 'graphics',
            component: () => import('@/views/GraphicsView.vue'),
            meta: { showHeader: true, area: 'graphics' },
            redirect: (to) => ({ path: '/graphics/onair', query: to.query }),
            children: [
                {
                    path: 'composer',
                    name: 'graphics-composer',
                    component: () => import('@/components/graphics/GraphicsComposer.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'onair',
                    name: 'graphics-onair',
                    component: () => import('@/components/graphics/GraphicsOnAir.vue'),
                    meta: { showHeader: true, roles: ALL },
                },
                {
                    path: 'templates',
                    name: 'graphics-templates',
                    component: () => import('@/components/graphics/GraphicsLibrary.vue'),
                    meta: { showHeader: true, roles: ALL },
                },
                {
                    // The former Live now page: its controls are in On air.
                    path: 'live',
                    name: 'graphics-live',
                    redirect: (to) => ({ name: 'graphics-onair', query: to.query }),
                },
                {
                    path: 'channel/:kind(logo|ticker|lshape)',
                    name: 'graphics-channel-editor',
                    component: () => import('@/components/graphics/GraphicsChannelEditor.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'logo',
                    name: 'graphics-logo',
                    redirect: (to) => ({
                        name: 'graphics-channel-editor',
                        params: { kind: to.hash === '#ticker' ? 'ticker' : 'logo' },
                        query: to.query,
                    }),
                },
                {
                    path: 'lshape',
                    name: 'graphics-lshape',
                    redirect: (to) => ({
                        name: 'graphics-channel-editor',
                        params: { kind: 'lshape' },
                        query: to.query,
                    }),
                },
                {
                    path: 'sources',
                    name: 'graphics-sources',
                    component: () => import('@/components/graphics/GraphicsSources.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'xmltv',
                    name: 'graphics-xmltv',
                    component: () => import('@/components/graphics/GraphicsGuideLogo.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'subtitles',
                    name: 'graphics-subtitles',
                    component: () => import('@/components/graphics/GraphicsSubtitles.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'scenes',
                    name: 'graphics-scenes',
                    redirect: (to) => ({ name: 'graphics-templates', query: to.query }),
                },
                {
                    // Moved to Settings › External control, with the live and SCTE-35 keys.
                    path: 'api',
                    name: 'graphics-api',
                    redirect: (to) => ({ name: 'settings-remote', query: to.query, hash: '#graphics' }),
                },
            ],
        },
        {
            path: '/schedule',
            name: 'schedule',
            component: () => import('@/views/ScheduleView.vue'),
            meta: { showHeader: true, area: 'schedule' },
            // The live API moved to Settings › External control; old links follow it.
            beforeEnter: (to) =>
                to.hash === '#live-api' ? { name: 'settings-remote', query: to.query, hash: '#live-api' } : true,
        },
        {
            path: '/media',
            name: 'media',
            component: () => import('@/views/MediaView.vue'),
            meta: { showHeader: true, area: 'storage' },
        },
        {
            path: '/report',
            name: 'report',
            component: () => import('@/views/ReportView.vue'),
            meta: { showHeader: true, area: 'report' },
        },
        {
            // The log moved into the settings; old links still land there.
            path: '/logging',
            name: 'logging',
            redirect: (to) => ({ path: '/configure/logging', query: to.query }),
        },
        {
            path: '/configure',
            name: 'configure',
            component: () => import('@/views/ConfigureView.vue'),
            meta: { showHeader: true },
            redirect: (to) => ({ path: '/configure/general', query: to.query }),
            children: [
                {
                    path: 'general',
                    name: 'settings-general',
                    component: () => import('@/components/settings/SettingsGeneral.vue'),
                    meta: { showHeader: true, roles: ALL },
                },
                {
                    path: 'logging',
                    name: 'settings-logging',
                    component: () => import('@/views/LoggingView.vue'),
                    meta: { showHeader: true, roles: ALL, area: 'log' },
                },
                {
                    path: 'output',
                    name: 'settings-output',
                    component: () => import('@/components/settings/SettingsOutput.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'programming',
                    name: 'settings-programming',
                    component: () => import('@/components/settings/SettingsProgramming.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'media',
                    name: 'settings-media',
                    component: () => import('@/components/settings/SettingsMedia.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    // Split into Programming and Media; old links land on the first.
                    path: 'playlist',
                    name: 'settings-playlist',
                    redirect: (to) => ({ path: '/configure/programming', query: to.query }),
                },
                {
                    // Moved to its own tab; old links still land there.
                    path: 'logo',
                    name: 'settings-logo',
                    redirect: (to) => ({ path: '/graphics/logo', query: to.query }),
                },
                {
                    path: 'audio',
                    name: 'settings-audio',
                    component: () => import('@/components/settings/SettingsAudio.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'recording',
                    name: 'settings-recording',
                    component: () => import('@/components/settings/SettingsRecording.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 's3',
                    name: 'settings-s3',
                    component: () => import('@/components/settings/SettingsS3.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'breaks',
                    name: 'settings-breaks',
                    component: () => import('@/components/settings/SettingsBreaks.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'alerts',
                    name: 'settings-alerts',
                    component: () => import('@/components/settings/SettingsAlerts.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    path: 'remote',
                    name: 'settings-remote',
                    component: () => import('@/components/settings/SettingsRemote.vue'),
                    meta: { showHeader: true, roles: ADMINS },
                },
                {
                    // Its settings moved to Programming, Audio, Log and External control.
                    path: 'advanced',
                    name: 'settings-advanced',
                    redirect: (to) => ({ path: '/configure/programming', query: to.query }),
                },
                {
                    path: 'channels',
                    name: 'settings-channels',
                    component: () => import('@/components/settings/SettingsChannels.vue'),
                    meta: { showHeader: true, roles: ['global_admin'] },
                },
                {
                    path: 'users',
                    name: 'settings-users',
                    component: () => import('@/components/settings/SettingsUsers.vue'),
                    meta: { showHeader: true, roles: ALL },
                },
                {
                    path: 'activity',
                    name: 'settings-activity',
                    component: () => import('@/components/settings/SettingsActivity.vue'),
                    meta: { showHeader: true, roles: ['global_admin'] },
                },
                {
                    path: 'server',
                    name: 'settings-server',
                    component: () => import('@/components/settings/SettingsServer.vue'),
                    meta: { showHeader: true, roles: ['global_admin'] },
                },
                {
                    path: 'updates',
                    name: 'settings-updates',
                    component: () => import('@/components/settings/SettingsUpdates.vue'),
                    meta: { showHeader: true, roles: ['global_admin'] },
                },
            ],
        },
        // An unknown address (an old bookmark, a page that was removed) opens
        // the home page instead of a blank screen without the menu.
        {
            path: '/:pathMatch(.*)*',
            redirect: '/',
        },
    ],
})

router.beforeEach(async (to) => {
    if (!confirmEditorNavigation(to)) {
        return false
    }

    const auth = useAuth()
    const configStore = useConfig()

    if (to.name === 'home') {
        const setupResponse = await fetch('/api/setup').catch(() => undefined)
        if (setupResponse?.ok && (await setupResponse.json()).required) {
            return { name: 'init' }
        }
    }

    await auth.inspectToken()

    const isVerificationRoute = to.name === 'verification'
    const isPublicRoute = to.meta.public === true

    if (isVerificationRoute) {
        if (auth.isLogin) {
            return { name: 'home' }
        }
        if (!auth.verificationPending) {
            return { name: 'login' }
        }
        return
    }

    if (!auth.isLogin && !isPublicRoute) {
        // const loc = i18n.locale.value === 'en-US' ? '' : `${i18n.locale.value}/`
        return { name: 'login' }
    }

    if (auth.isLogin && to.name === 'login') {
        return { name: 'home' }
    }

    if (!isPublicRoute) {
        const channelQuery = Array.isArray(to.query.channel) ? to.query.channel[0] : to.query.channel
        const channelId = channelQuery ? Number(channelQuery) : undefined
        await configStore.configInit(Number.isSafeInteger(channelId) ? channelId : undefined)
    }

    const allowedRoles = to.meta.roles as string[] | undefined

    if (allowedRoles && !allowedRoles.includes(auth.role)) {
        return { name: to.path.startsWith('/graphics') ? 'graphics-onair' : 'settings-general', query: to.query }
    }

    // An operator opens only the pages of the areas they were given.
    const areas = pageAreas(to.meta.area)

    if (areas.length && !areas.some((area) => auth.canUse(area))) {
        return { name: 'home', query: to.query }
    }

    return
})

export default router
