#!/usr/bin/env bash
set -euo pipefail

component=$1
image=$2
input=/dev/null
rules=$(dirname "$0")/../../agent/rules/default.yar
case "$component" in
    backend)
        input=$(mktemp)
        trap 'rm -f -- "$input"' EXIT
        python3 -c 'import json, sys; json.dump([sys.stdin.read()], sys.stdout)' < "$rules" > "$input"
        command='
            test -x /usr/local/bin/app-mon-backend
            test "$(id -u)" = 65532
            /usr/bin/age --version
            /usr/bin/age-keygen --version
            pg_dump --version | grep "PostgreSQL) 16[.]"
            pg_restore --version | grep "PostgreSQL) 16[.]"
            test ! -e /usr/bin/yara && test ! -e /usr/bin/yarac || exit 1
            for path in /usr/lib/libyara* /usr/share/appmon/packages/*yara*; do
                test ! -e "$path"
            done
            appmon-rule-check
            echo "[\"rule a { condition: filesize < 256 }\",\"rule b { condition: filesize > 512 }\"]" | appmon-rule-check
            for bad in "YARA" "[]" "[\"rule invalid { condition: }\"]" "[\"include \\\"other.yar\\\"\"]"; do
                if echo "$bad" | appmon-rule-check; then exit 1; fi
            done
            echo "YARA-X rule validation passed"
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
