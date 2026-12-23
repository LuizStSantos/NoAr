export {}

declare global {
    interface UpdateChange {
        commit: string
        /** First line of the commit message. */
        title: string
    }

    interface UpdateRelease {
        /** Its version, such as `1.1.0`. */
        version: string | null
        commit: string
        /** When the image was published, Unix milliseconds. */
        published_at: number | null
        /** Commits since the installed one, newest first, up to 30. */
        changes: UpdateChange[]
        change_count: number | null
        /** GitHub page with the changes. */
        url: string
    }

    interface UpdaterStatus {
        /** Its address and token are set. */
        configured: boolean
        /** It answered just now. */
        connected: boolean
        address: string | null
        error: string | null
    }

    interface UpdateStatus {
        version: string
        /** Empty for a build without a commit, such as a local one. */
        commit: string | null
        /** When the installed commit was made, Unix milliseconds. */
        commit_time: number | null
        latest: UpdateRelease | null
        available: boolean
        /** Unix milliseconds of the last check. */
        checked_at: number | null
        error: string | null
        /** The last check failed because the server has no DNS server. Older servers leave it out. */
        dns_missing?: boolean
        auto_check: boolean
        repository: string
        /** Install a new version at `update_time` on its own. */
        auto_update: boolean
        /** Server time, `HH:MM`. */
        update_time: string
        /** A one-off install, Unix milliseconds. */
        scheduled_at: number | null
        updater: UpdaterStatus
    }
}
