/** @type {import('tailwindcss').Config} */
export default {
  darkMode: ["class"],
  content: [
    "./index.html",
    "./src/**/*.{js,ts,jsx,tsx}",
  ],
  theme: {
    extend: {
      fontFamily: {
        sans:    ['Outfit', 'sans-serif'],
        heading: ['Outfit', 'sans-serif'],
        mono:    ['IBM Plex Mono', 'monospace'],
      },
      fontSize: {
        'xs':  ['12px', { lineHeight: '16px' }],
        'sm':  ['14px', { lineHeight: '20px' }],
        'md':  ['16px', { lineHeight: '24px' }],
        'lg':  ['18px', { lineHeight: '28px' }],
        'xl':  ['30px', { lineHeight: '36px' }],
      },
      colors: {
        /* ── TailAdmin Dark Palette ── */
        'nw': {
          bg:             '#1C2434',
          surface:        '#24303F',
          'surface-2':    '#1C2434',
          'surface-muted':'#101828',
          border:         '#2E3A47',
          'border-muted': '#1d2939',
          'border-strong':'#344054',
          text:           '#DEE4EE',
          'text-secondary':'#a3adbc',
          'text-tertiary': '#d0d5dd',
          'text-muted':   '#a3adbc',
          primary:        '#3C50E0',
          'primary-ink': '#a5b4fc',
          'danger-ink': '#fca5a5',
          'success-ink': '#6ee7b7',
          'info-ink': '#93c5fd',
          'primary-dim':  '#3347cc',
          success:        '#10b981',
          warning:        '#f59e0b',
          danger:         '#ef4444',
          info:           '#3b82f6',
        },
        /* shadcn compatibility */
        background:  'hsl(var(--background))',
        foreground:  'hsl(var(--foreground))',
        card: {
          DEFAULT:    'hsl(var(--card))',
          foreground: 'hsl(var(--card-foreground))',
        },
        popover: {
          DEFAULT:    'hsl(var(--popover))',
          foreground: 'hsl(var(--popover-foreground))',
        },
        primary: {
          DEFAULT:    'hsl(var(--primary))',
          foreground: 'hsl(var(--primary-foreground))',
        },
        secondary: {
          DEFAULT:    'hsl(var(--secondary))',
          foreground: 'hsl(var(--secondary-foreground))',
        },
        muted: {
          DEFAULT:    'hsl(var(--muted))',
          foreground: 'hsl(var(--muted-foreground))',
        },
        accent: {
          DEFAULT:    'hsl(var(--accent))',
          foreground: 'hsl(var(--accent-foreground))',
        },
        destructive: {
          DEFAULT:    'hsl(var(--destructive))',
          foreground: 'hsl(var(--destructive-foreground))',
        },
        border: 'hsl(var(--border))',
        input:  'hsl(var(--input))',
        ring:   'hsl(var(--ring))',
      },
      borderRadius: {
        'xs': '6px',
        'sm': '8px',
        'md': '12px',
        'lg': '16px',
        'xl': '20px',
        '2xl':'24px',
        DEFAULT: 'var(--radius)',
      },
      transitionDuration: {
        'instant': '150ms',
        'fast':    '300ms',
      },
      animation: {
        'gradient-slow': 'gradient 15s ease infinite',
        'pulse-dot':     'pulseDot 2s ease-in-out infinite',
      },
      keyframes: {
        gradient: {
          '0%, 100%': { 'background-position': '0% 50%' },
          '50%':      { 'background-position': '100% 50%' },
        },
        pulseDot: {
          '0%, 100%': { opacity: '1' },
          '50%':      { opacity: '0.4' },
        },
      },
      boxShadow: {
        'nw-sm':  '0 1px 2px rgba(0,0,0,0.3)',
        'nw-md':  '0 4px 12px rgba(0,0,0,0.4)',
        'nw-lg':  '0 8px 24px rgba(0,0,0,0.5)',
        'nw-primary': '0 4px 20px rgba(60,80,224,0.3)',
      },
    },
  },
  plugins: [require("tailwindcss-animate")],
}
