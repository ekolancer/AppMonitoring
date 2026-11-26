import { Loader2 } from "lucide-react";

export function Spinner({ size = 35 }) {
  return <Loader2 size={size} className="animate-spin text-indigo-600" />;
}
