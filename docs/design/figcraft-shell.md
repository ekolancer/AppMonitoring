# FigCraft shell implementation

Branch: `codex/figcraft-shell-design-system`.
Design source: `Appmon-Frontend-Design.figcraft`, `Shell/Topbar` (65187), `Shell/Sidebar` (65186), interactive monitoring filters (134340).

## Implemented

- Existing semantic light/dark colors in `theme.css` remain the source of truth. `shell.css` adds spacing, radii, control dimensions and shell layout tokens with styles scoped to the shell.
- `components/shell/Topbar.jsx`: accessible language menu, desktop segmented theme control, compact theme toggle, existing search, command palette, admin configuration/users and logout callbacks.
- `components/shell/Sidebar.jsx`: grouped navigation, independent expand/collapse control, Online/Offline/SSL status dots and live counts, active/current/hover/focus states, fixed Help/account/backend footer.
- Desktop uses 260px sidebar and 70px header. Below 1024px the existing Radix drawer remains. Below 640px search occupies its own row; 390px header is 160px tall. Very narrow 320px screens can wrap utilities further to preserve every action and 44px controls.
- Existing role guards, API calls, polling, jobs, data filtering and page rendering stay in App.jsx. Language/theme storage keys are unchanged. ThemeToggle retains its compact default for login.

Page body redesigns (Dashboard, Domain Management, SLA, WebShield) are separate work. Current page bodies continue to render the existing implementation.

## Validation (2026-12-16)

- Production build passes. Vite reports its existing bundle size advisory (main JS around 937 KB uncompressed).
- Existing 21 Node tests pass.
- ESLint passes on changed JSX/context files; pilot lint passes (48 existing pilot files).
- Browser: 45 assertions across desktop 1440 dark/light admin, tablet 768 admin, mobile 390 admin/viewer and 320 admin. Checks cover document overflow, role controls, language change, both theme controls, command dialog, collapse/expand, filter selection and no runtime page errors.
- Screenshots use intercepted local API fixture data and local Outfit font loading in the browser harness. No fixture or authentication bypass is shipped in the app. Live backend integration and every destination page were not exhaustively tested.

Run locally from `frontend/netwatch-ui`: `npm run dev -- --host 127.0.0.1 --port 3224`. Normal authentication/backend configuration still applies.
