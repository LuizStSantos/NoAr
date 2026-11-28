#!/bin/sh
# /usr/local/bin/noar: run NoAr as its own user, not as root.
#
# Started as root (the container start, or `docker exec noar noar ...`), it
# drops to NOAR_UID:NOAR_GID (1000:1000 by default) with the groups of the
# devices given to the container: render nodes, sound, video capture and
# DeckLink cards. Files it writes then stay NoAr's. NOAR_UID=0 keeps root.
# Started as another user (`docker run --user`), it runs NoAr as that user.
set -e

program=/usr/local/libexec/noar
uid=${NOAR_UID:-1000}
gid=${NOAR_GID:-1000}

# The entrypoint leaves /run/noar-as-root when NoAr could not run as its
# user and kept root: a command started later stays root with it.
if [ "$(id -u)" != 0 ] || [ "$uid" = 0 ] || [ -e /run/noar-as-root ]; then
    exec "$program" "$@"
fi

groups=$gid

for device in /dev/dri/* /dev/snd/* /dev/video* /dev/blackmagic/* /dev/dvb/*/*; do
    [ -c "$device" ] || continue
    group=$(stat -c %g "$device")

    case ",$groups," in
        *",$group,"*) ;;
        *) groups="$groups,$group" ;;
    esac
done

export HOME=/home/noar USER=noar LOGNAME=noar

exec setpriv --reuid="$uid" --regid="$gid" --groups="$groups" \
    --inh-caps=-all --no-new-privs \
    "$program" "$@"
