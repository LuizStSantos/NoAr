#!/bin/bash
# /usr/local/bin/noar-entrypoint: prepare the container as root, then start
# NoAr, which runs as its own user (see noar.sh).
set -e

uid=${NOAR_UID:-1000}
gid=${NOAR_GID:-1000}
# Tells `noar` started with `docker exec` that NoAr kept running as root.
as_root=/run/noar-as-root

say() {
    echo "noar-entrypoint: $*" >&2
}

# A command as the user NoAr runs as.
as_noar() {
    setpriv --reuid="$uid" --regid="$gid" --clear-groups "$@" 2>/dev/null
}

# The mount points inside a folder, such as the server's own media mounted
# into the storage; with `writable`, only those not mounted read-only.
mounts_in() {
    local mount options

    while read -r _ _ _ _ mount options _; do
        # Octal escapes, such as \040 for a space.
        mount=$(printf '%b' "$mount")

        if [[ $mount == "$1"/* && ( $2 != writable || ,$options, != *,ro,* ) ]]; then
            printf '%s\n' "$mount"
        fi
    done < /proc/self/mountinfo
}

# Give NoAr the files of a folder it keeps: a NoAr that ran as root (an older
# image, or NOAR_UID=0) left them root's. Volumes mounted inside the folder
# are left as they are.
own() {
    local folder=$1 mount prune=()

    while IFS= read -r mount; do
        prune+=(-path "$mount" -prune -o)
    done < <(mounts_in "$folder")

    find "$folder" "${prune[@]}" \( ! -user "$uid" -o ! -group "$gid" \) \
        -exec chown -h "$uid:$gid" {} + ||
        say "could not give every file in $folder to $uid:$gid"
}

if [[ $(id -u) == 0 ]]; then
    # NoAr reads the system time zone from /etc/localtime, not from TZ: point
    # it at TZ on every start, so the TZ of the compose file sets it.
    if [[ -n $TZ && -f /usr/share/zoneinfo/$TZ ]]; then
        ln -sf "/usr/share/zoneinfo/$TZ" /etc/localtime
        echo "$TZ" > /etc/timezone
    fi

    rm -f "$as_root"

    if [[ $uid != 0 ]]; then
        database=$(dirname "${DB:-/data/db/noar.db}")
        mkdir -p /data "$database"

        own /home/noar
        own /data

        if [[ $database != /data && $database != /data/* ]]; then
            own "$database"
        fi

        if as_noar test -w "$database" && as_noar test -w /home/noar; then
            # Folders mounted into /data that NoAr cannot write: it plays
            # what they hold, but uploads, moves and deletions there fail.
            while IFS= read -r mount; do
                if [[ -d $mount ]] && ! as_noar test -w "$mount"; then
                    say "NoAr ($uid:$gid) cannot write $mount: give it to $uid:$gid," \
                        "or set NOAR_UID and NOAR_GID to its owner"
                fi
            done < <(mounts_in /data writable)
        else
            # Rootless Docker, or a database folder on a share that refuses
            # the change of owner: keep running as root, as older images did.
            say "NoAr ($uid:$gid) cannot write $database; it keeps running as root." \
                "Set NOAR_UID and NOAR_GID to the owner of the data folder."
            touch "$as_root"
        fi
    fi
fi

exec noar "$@"
