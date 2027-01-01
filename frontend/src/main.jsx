import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import './index.css'
import "./globals.css"
import "./theme.css"
import "./shell.css"
import "./dashboard.css"
import { TooltipLayer } from "./components/TooltipLayer"
import App from './App.jsx'
import './noc-overlays.css'
import "./noc-forms.css"
import "./noc-tables.css"
import "./noc-states.css"
import "./noc-actions.css"
import "./noc-badges.css"
import "./noc-popovers.css"
import "./noc-navigation.css"
import "./noc-charts.css"
import "./noc-panels.css"
import "./noc-headers.css"

createRoot(document.getElementById('root')).render(
  <StrictMode>
    <TooltipLayer />
    <App />
  </StrictMode>,
)
