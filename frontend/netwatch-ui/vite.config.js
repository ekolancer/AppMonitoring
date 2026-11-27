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
    resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
    server: { host: "127.0.0.1", port: 3223, strictPort: true, proxy },
    preview: { host: "127.0.0.1", port: 3223, strictPort: true, proxy },
  };
});
