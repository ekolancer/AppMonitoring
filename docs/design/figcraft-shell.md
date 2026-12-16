> Pembaruan16Desember2026: [penyederhanaan header](header-simplification-review-20261216.md) menggantikan spesifikasi bahasa/tema dan header dua pencarian di bawah. Bagian lama adalah catatan historis.

# FigCraft shell implementation

Design source: `Appmon-Frontend-Design.figcraft`, `Shell/Topbar` (65187), `Shell/Sidebar` (65186), interactive monitoring filters (134340).

## Implemented

- Existing semantic light/dark colors in `theme.css` remain the source of truth. `shell.css` adds spacing, radii, control dimensions and shell layout tokens with styles scoped to the shell.
- `components/shell/Topbar.jsx`: accessible language menu, desktop segmented theme control, compact theme toggle, existing search, command palette, admin configuration/users and logout callbacks.
- `components/shell/Sidebar.jsx`: grouped navigation, independent expand/collapse control, Online/Offline/SSL status dots and live counts, active/current/hover/focus states, fixed Help/account/backend footer.
- Desktop uses 260px sidebar and 70px header. Below 1024px the existing Radix drawer remains. Below 640px search occupies its own row; 390px header is 160px tall. Very narrow 320px screens can wrap utilities further to preserve every action and 44px controls.
- Existing role guards, API calls, polling, jobs, data filtering and page rendering stay in App.jsx. Language/theme storage keys are unchanged. ThemeToggle retains its compact default for login.

Page body redesigns (Dashboard, Domain Management, SLA, WebShield) are separate work. Current page bodies continue to render the existing implementation.
