import { defineConfig, loadEnv } from "vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import process from "node:process";

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), "APPMON_");
  const target = process.env.APPMON_DEV_PROXY_TARGET || env.APPMON_DEV_PROXY_TARGET || "http://127.0.0.1:8223";
  const proxy = {
    "^/api(?:/|$)": {
      target,
      changeOrigin: true,
      rewrite: (path) => path.replace(/^\/api(?=\/|$)/, "") || "/",
    },
  };
  return {
    plugins: [react()],
    build: {
      rolldownOptions: {
        output: {
          codeSplitting: {
            groups: [
              // Keep static login dependencies together without pulling in lazy routes.
              { name: "shell", test: /\/index\.html$/, priority: 3 },
              // Direct incident links use scrolling and icons, but do not need the selector.
              {
                name: "navigation",
                priority: 2,
                minShareCount: 2,
                test: id => id.includes("/lucide-react/")
                  || /\/src\/(components\/ui\/scroll-area\.jsx|lib\/period\.js)$/.test(id),
              },
              {
                name: "shared-ui",
                minShareCount: 2,
                test: id => /\/src\/lib\/(domain-groups|i18n)\.js$/.test(id)
                  || /\/src\/components\/(ui\/(Pill|select)\.jsx|useDomainChecks\.js|EndpointResults\.jsx)$/.test(id),
              },
            ],
          },
        },
      },
    },
    resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
    server: { host: "127.0.0.1", port: 3223, strictPort: true, proxy },
    preview: { host: "127.0.0.1", port: 3223, strictPort: true, proxy },
  };
});
