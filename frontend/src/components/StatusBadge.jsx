import {
  Activity, CircleCheck, CircleX, Clock, LoaderCircle, Radio, RefreshCw,
  List, Settings, TriangleAlert, Users,
} from "lucide-react";
import { domainHealthLabels } from "../lib/helpers";

const icons = { ok: CircleCheck, info: Activity, warn: TriangleAlert, bad: CircleX, idle: Clock, pause: Settings };
const aliases = {
  green: "ok", success: "ok", blue: "info", amber: "warn", warning: "warn",
  red: "bad", danger: "bad", neutral: "idle",
};

export function StatusBadge({ tone, icon, children, compact, className = "", ...props }) {
  const color = Object.hasOwn(icons, tone) ? tone : Object.hasOwn(aliases, tone) ? aliases[tone] : "idle";
  const Icon = icon === undefined ? icons[color] : icon;
  return (
    <span {...props} className={("noc-badge " + className).trim()} data-badge={color} data-compact={compact || undefined}>
      {Icon && <Icon size={compact ? 14 : 16} aria-hidden="true" />}
      <span>{children}</span>
    </span>
  );
}

const healthStyles = {
  healthy: ["ok"], degraded: ["warn"], unstable: ["warn", Activity],
  down: ["bad"], application_error: ["bad", TriangleAlert], maintenance: ["pause"],
  stale: ["idle"], unknown: ["idle", Radio],
};

export function HealthBadge({ health, checking, ...props }) {
  const [tone, icon] = healthStyles[health] ?? healthStyles.unknown;
  return (
    <StatusBadge {...props} data-health={health} tone={tone} icon={checking ? LoaderCircle : icon}>
      {domainHealthLabels[health] ?? domainHealthLabels.unknown}
    </StatusBadge>
  );
}

export function RoleBadge({ admin, children }) {
  return <StatusBadge data-role-badge="" tone={admin ? "pause" : "info"} icon={Users}>{children}</StatusBadge>;
}

const deliveryStyles = {
  pending: ["warn", Clock], started: ["info"], sent: ["ok"], failed: ["bad"],
  retry_scheduled: ["warn", RefreshCw], unconfirmed: ["warn"],
  grouped: ["idle", List], cancelled: ["idle", CircleX],
};

export function DeliveryBadge({ status, children }) {
  const [tone, icon] = deliveryStyles[status] ?? ["idle"];
  return <StatusBadge tone={tone} icon={icon} data-status={status}>{children}</StatusBadge>;
}

const jobStyles = {
  pending: ["idle"], running: ["info", RefreshCw], completed: ["ok"],
  failed: ["bad"], cancelled: ["idle", CircleX],
};

export function JobBadge({ status, children }) {
  const [tone, icon] = jobStyles[status] ?? ["idle"];
  return <StatusBadge tone={tone} icon={icon} data-status={status}>{children}</StatusBadge>;
}
