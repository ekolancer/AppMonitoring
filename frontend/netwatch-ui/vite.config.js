import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import path from "path"; // Tambahkan ini

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],

  resolve: {
    alias: {
      "@": path.resolve(__dirname, "./src"),
    },
  },
  
  server: {
    host: "0.0.0.0",
    port: 5173,
    proxy: {
      // Proxy /api/* requests to backend
      "/api": {
        target: "http://backend:8000",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/api/, ""), // Remove /api prefix
      },
    },
  },
});
