#!/bin/sh
set -eu
umask 077

host=${APPMON_TLS_HOST:-}
port=${APPMON_HTTPS_PORT:-443}
case "${APPMON_HSTS_MODE:-off}" in
    off) hsts="" ;;
    on) hsts="max-age=300" ;;
    clear) hsts="max-age=0" ;;
    *) echo "APPMON_HSTS_MODE must be off, on, or clear" >&2; exit 1 ;;
esac
case "$host" in
    *[!a-z0-9.-]*) echo "APPMON_TLS_HOST must be a lowercase DNS name" >&2; exit 1 ;;
esac
case "$port" in
    *[!0-9]*) echo "APPMON_HTTPS_PORT is invalid" >&2; exit 1 ;;
esac
if [ "${#host}" -gt 253 ] || ! printf '%s\n' "$host" | grep -Eq '^([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$'; then
    echo "APPMON_TLS_HOST must be a lowercase DNS name" >&2
    exit 1
fi
if ! printf '%s\n' "$port" | grep -Eq '^[1-9][0-9]{0,4}$' || [ "$port" -gt 65535 ]; then
    echo "APPMON_HTTPS_PORT is invalid" >&2
    exit 1
fi
if [ ! -r /run/appmon-tls/fullchain.pem ] || [ ! -r /run/appmon-tls/privkey.pem ]; then
    echo "AppMon TLS certificate or key is unavailable" >&2
    exit 1
fi
authority="$host"
if [ "$port" != 443 ]; then
    authority="$host:$port"
fi
sed -e "s/__APPMON_TLS_HOST__/$host/g" -e "s/__APPMON_TLS_AUTHORITY__/$authority/g" \
    -e "s/__APPMON_HSTS__/$hsts/g" \
    /etc/nginx/appmon/nginx-https.conf.template > /tmp/appmon-https.conf
sed 's@/etc/nginx/conf.d/\*.conf@/tmp/appmon-https.conf@' \
    /etc/nginx/nginx.conf > /tmp/appmon-nginx.conf
exec nginx -c /tmp/appmon-nginx.conf -g 'daemon off;'
