#!/bin/sh

if [ -n "${UMASK}" ]; then
    umask "${UMASK}"
fi

if [ -r /etc/nomidocloud-password.sh ]; then
    . /etc/nomidocloud-password.sh
fi

if [ -d /etc/nomidocloud-password.d ]; then
    for f in /etc/nomidocloud-password.d/*.sh; do
        if [ -r "${f}" ]; then
            . "${f}"
        fi
    done
fi

# Read-only rootfs: the temporary folder lives on a writable tmpfs
mkdir -p "${TMP_FOLDER:-/tmp/vw-tmp}" 2>/dev/null || true

exec /nomidocloud-password "${@}"
