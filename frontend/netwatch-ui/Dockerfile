# ── Stage 1: Build Vite app ──────────────────────────────────────────────────
FROM node:20-alpine AS builder

WORKDIR /app

COPY package*.json ./
RUN npm ci

COPY . .

ARG VITE_API_BASE=/api
ENV VITE_API_BASE=$VITE_API_BASE

RUN npm run build

# ── Stage 2: Serve dengan nginx-unprivileged ─────────────────────────────────
FROM nginxinc/nginx-unprivileged:alpine

# Salin konfigurasi virtual host
COPY nginx.conf /etc/nginx/conf.d/default.conf

# Salin hasil build Vite
COPY --from=builder /app/dist /usr/share/nginx/html

# ── Fix read_only filesystem ──────────────────────────────────────────────────
# Masalah: nginx.conf utama (bawaan image) hardcode error_log ke
# /var/log/nginx/error.log — dibuka SEBELUM conf.d/ kita dimuat.
# Dengan read_only:true di compose, tmpfs di-mount SETELAH container start,
# sehingga nginx sudah crash duluan sebelum tmpfs siap.
#
# Solusi: hapus direktori /var/log/nginx dan ganti dengan symlink ke /tmp/log
# yang juga kita siapkan. Nginx akan tulis ke /tmp/log/* yang writable via tmpfs.
# Tambahan: buat juga semua cache subdir agar tidak crash saat runtime.
USER root

RUN set -eux; \
    # Buat semua cache subdir yang dibutuhkan nginx
    mkdir -p \
        /var/cache/nginx/client_temp \
        /var/cache/nginx/proxy_temp \
        /var/cache/nginx/fastcgi_temp \
        /var/cache/nginx/uwsgi_temp \
        /var/cache/nginx/scgi_temp; \
    \
    # Set ownership ke user nginx (uid 101 di nginx-unprivileged)
    chown -R 101:101 \
        /var/cache/nginx \
        /usr/share/nginx/html

USER 101

EXPOSE 8080
CMD ["nginx", "-g", "daemon off;"]