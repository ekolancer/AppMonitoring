#!/usr/bin/env bash
set -euo pipefail

component=$1
image=$2
input=/dev/null
rules=$(dirname "$0")/../../agent/rules/default.yar
case "$component" in
    backend)
        input=$rules
        command='
            test -x /usr/local/bin/app-mon-backend
            test "$(id -u)" = 65532
            /usr/bin/age --version
            /usr/bin/age-keygen --version
            pg_dump --version | grep "PostgreSQL) 16[.]"
            pg_restore --version | grep "PostgreSQL) 16[.]"
            version=$(yara --version)
            test "$version" = "$(yarac --version)"
            test "$(printf "%s\n" 4.6.0 "$version" | sort -V | head -1)" = 4.6.0
            echo "YARA $version"
            test -s /usr/share/appmon/packages/libyara10.control
            cat > /tmp/smoke.yar
            /usr/bin/yarac --fail-on-warnings /tmp/smoke.yar /tmp/smoke.yarc
            yara -C /tmp/smoke.yarc /tmp/smoke.yar >/dev/null
        '
        ;;
    frontend)
        command='nginx -v && test -s /usr/share/nginx/html/index.html'
        ;;
    database)
        command='
            postgres --version | grep "PostgreSQL) 16[.]"
            timescaledb-tune --version
            test -s /usr/local/lib/postgresql/timescaledb-2.17.2.so
            test -s /usr/local/lib/postgresql/timescaledb-tsl-2.17.2.so
            command -v su-exec
        '
        ;;
    agent)
        input=$rules
        command='
            test "$(id -u)" = 65532
            appmon-agent --version
            cat > /tmp/smoke.yar
            appmon-agent compile-rules --rules /tmp/smoke.yar
        '
        ;;
    *)
        echo "Unknown runtime image" >&2
        exit 2
        ;;
esac
docker run --rm -i --platform linux/amd64 --network none --entrypoint sh "$image" -ec "$command" < "$input"
