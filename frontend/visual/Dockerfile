# Keep this image in sync with @playwright/test in package-lock.json.
FROM mcr.microsoft.com/playwright:v1.66.1-noble@sha256:6e51ecafc37cbc4a35e851b5610767561f89e7f0de7d2e91032b74a24f854199
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --ignore-scripts --no-audit --no-fund
COPY index.html vite.config.js postcss.config.js tailwind.config.js playwright.config.mjs ./
COPY public/ public/
COPY src/ src/
COPY visual/*.mjs ./visual/
ENV CI=true
ENTRYPOINT ["./node_modules/.bin/playwright", "test", "--forbid-only"]
