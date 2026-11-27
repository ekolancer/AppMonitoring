export type Role = 'admin' | 'user';
export interface LoginResponse { access_token: string; token_type: 'bearer'; username: string; role: Role; expires_in: number }
export interface Principal { username: string; role: Role }
export interface ConfigEnvelope {
  revision: number;
  settings: Record<string, unknown>;
  secret_status?: Record<string, boolean>;
}
export type SecretOperation = { op: 'set'; value: string } | { op: 'clear' };
export interface ConfigPatch { revision: number; settings?: Record<string, unknown>; secrets?: Record<string, SecretOperation> }
export interface IntervalOptions { options: {label:string; seconds:number; active:boolean}[]; current_label:string; current_seconds:number }
export interface RequestOptions { signal?: AbortSignal; timeoutMs?: number }
export interface Domain {
  domain:string; in_use:boolean; is_active:boolean; added_at:string;
  scan_interval_override:number|null; allow_http_fallback:boolean; health_policy:'legacy_lt500'|'healthy_2xx3xx';
  [key:string]:unknown;
}
export interface MonitoringResult {
  domain:string; checked_at:string|null; monitoring_paused:boolean; stale:boolean;
  http:null|{online:boolean; status_code:number|null; latency_ms:number|null; [key:string]:unknown};
  ssl:null|{valid:boolean; days_remaining:number|null; grade:string|null; [key:string]:unknown};
  error:string|null;
}
export interface HistoryEnvelope { results:MonitoringResult[]; total:number|null; has_more:boolean; limit:number; offset:number }
export type JobStatus='pending'|'running'|'completed'|'failed'|'cancelled';
export interface Job {
  job_id:string; status:JobStatus; kind?:string; status_url?:string; submitted_at?:string; finished_at?:string|null;
  result?:MonitoringResult|null; error_code?:string|null; request_id?:string;
  progress?:{total:number; completed:number; failed:number};
  results?:{domain:string; status:JobStatus; error_code:string|null; result:MonitoringResult|null}[];
}
export interface MonitoringSubmission extends RequestOptions {
  timeout_seconds?:number; tls_port?:number; override_pause?:boolean; idempotencyKey?:string;
}
export interface JobPollingOptions extends RequestOptions { pollIntervalMs?:number; onUpdate?:(job:Job)=>void }
export interface Incident { incident_id:string; domain:string; opened_at:string; resolved_at:string|null; resolved:boolean; duration_seconds:number|null; trigger_reason:string }
export interface IncidentsEnvelope { incidents:Incident[]; total:number; limit:number; offset:number }
export interface OutboxItem { id:number; domain:string; severity:string; event_type:string|null; status:'pending'|'sent'|'failed'; attempts:number; created_at:string; next_attempt_at:string; last_error_code:string|null; terminal_reason:string|null }
export interface OutboxEnvelope { counts:Record<string,number>; held_import:number; items:OutboxItem[]; delivery_enabled:boolean; limit:number }
export interface SchedulerStatus { enabled:boolean; active_domains:number; pending_jobs:number; running_jobs:number; next_due_at:string|null; interval:number; interval_label:string; status_meaning:'schedule_eligibility' }
