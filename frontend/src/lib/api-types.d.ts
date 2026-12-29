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
  accepted_http_status_codes:number[]|null;
  required_http_keyword:string|null;
  forbidden_http_keyword:string|null;
  expected_http_title:string|null;
  expected_http_final_url:string|null;
  stable_html_selectors?:string[];
  http_title_tracking?:string[]|null;
  operational_note?:string|null; operational_note_updated_at?:string|null; operational_note_updated_by?:string|null;
  min_response_size_bytes?:number|null; max_response_size_bytes?:number|null;
  monitoring_endpoints?:{path:string; required:boolean; json_validation?:{pointer:string; expected:string|number|boolean|null}|null}[];
  criticality?:"critical"|"high"|"normal"|"low"|null;
  priority_boost_seconds?:number; default_incident_severity?:string;
  monitoring_profile:"standard"|"critical"|"api"|"slow_response"|"low_priority"|"custom";
  effective_monitoring:{
    interval_seconds:number; timeout_seconds:number; latency_threshold_ms:number|null;
    ssl_warn_days:number; ssl_critical_days:number; failure_confirmations:number;
  };
  check_timeout_override:number|null; latency_threshold_ms:number|null;
  ssl_warn_days_override:number|null; ssl_critical_days_override:number|null;
  failure_confirmations_override:number|null;
  scan_interval_override:number|null; allow_http_fallback:boolean; health_policy:'legacy_lt500'|'healthy_2xx3xx';
  [key:string]:unknown;
}
export interface NetworkTimings {
  dns_ms:number|null; tcp_ms:number|null; tls_ms:number|null;
  ttfb_ms:number|null; download_ms:number|null; total_ms:number|null;
}
export interface DnsRecordComparison {
  status:"baseline"|"unchanged"|"rotation"|"pending"|"changed";
  count:number;
}
export type ResponseSizeComparison =
  | {status:"warming_up"; sample_count:number}
  | {status:"stable"|"increased"|"decreased"; baseline_bytes:number; delta_bytes:number; sample_count:number};
export interface MonitoringResult {
  domain:string; checked_at:string|null; monitoring_paused:boolean; stale:boolean;
  flapping?:boolean; latency_anomaly?:boolean;
  endpoints?:{path:string; required:boolean; status:"passed"|"failed"|"skipped"; json_checked?:boolean; status_code:number|null; error:string|null; duration_ms:number|null}[];
  http_header_change?:{observed_at:string; changes:{field:string; before?:string|null; after?:string|null; redacted?:boolean}[]};
  redirect_change?:{kind:"added"|"removed"|"destination_changed"; observed_at:string; previous_origin:string; current_origin:string; path_changed:boolean};
  ssl_certificate_change?:{observed_at:string; identity:boolean; issuer:boolean; validity:boolean}|null;
  dns_comparison?:{a:DnsRecordComparison; aaaa:DnsRecordComparison};
  evidence?:{timings_ms?:NetworkTimings; [key:string]:unknown};
  http:null|{online:boolean; status_code:number|null; status_mismatch?:boolean|null; content_elements?:{selector:string; status:"baseline"|"observed"|"unchanged"|"changed"|"missing"|"ambiguous"|"empty"|"incomplete"|"not_html"|"invalid_encoding"|"too_long"; last_changed_at?:string|null}[]; title_comparison?:{status:"baseline"|"unchanged"|"changed"|"observed"|"incomplete"|"missing"|"not_html"|"invalid_encoding"|"too_long"|"excluded"; last_changed_at?:string|null}; response_size_actual_bytes?:number|null; response_size_comparison?:ResponseSizeComparison; response_size_read_bytes?:number|null; response_size_validation?:"matched"|"below_minimum"|"above_maximum"|"incomplete"|null; required_endpoint_failed?:boolean|null; keyword_validation?:"matched"|"missing"|"incomplete"; forbidden_keyword_validation?:"detected"|"clear"|"incomplete"; title_validation?:"matched"|"mismatch"|"missing"|"not_html"|"invalid_encoding"|"incomplete"; final_url_validation?:"matched"|"mismatch"|"incomplete"; redirect_chain?:string[]; accepted_status_codes?:number[]; latency_ms:number|null; latency_threshold_exceeded?:boolean|null; error?:string|null; [key:string]:unknown};
  ssl:null|{valid:boolean; days_remaining:number|null; grade:string|null; [key:string]:unknown};
  error:string|null;
}
export interface HistoryEnvelope { results:MonitoringResult[]; total:number|null; has_more:boolean; limit:number; offset:number }
export type JobStatus='pending'|'running'|'completed'|'failed'|'cancelled';
export interface Job {
  job_id:string; status:JobStatus; kind?:string; status_url?:string; submitted_at?:string; finished_at?:string|null;
  result?:MonitoringResult|null; error_code?:string|null; request_id?:string;
  progress?:{total:number; completed:number; failed:number; skipped?:number};
  results?:{domain:string; status:JobStatus; error_code:string|null; result:MonitoringResult|null}[];
}
export interface MonitoringSubmission extends RequestOptions {
  timeout_seconds?:number; tls_port?:number; override_pause?:boolean; idempotencyKey?:string;
}
export interface JobPollingOptions extends RequestOptions { pollIntervalMs?:number; onUpdate?:(job:Job)=>void }
export interface Incident { incident_id:string; domain:string; opened_at:string; resolved_at:string|null; resolved:boolean; duration_seconds:number|null; trigger_reason:string; severity?:string }
export interface IncidentsEnvelope { incidents:Incident[]; total:number; limit:number; offset:number }
export interface OutboxItem { id:number; domain:string; severity:string; event_type:string|null; status:'pending'|'sent'|'failed'|'cancelled'; attempts:number; created_at:string; next_attempt_at:string; last_error_code:string|null; terminal_reason:string|null }
export interface OutboxEnvelope { counts:Record<string,number>; held_import:number; items:OutboxItem[]; delivery_enabled:boolean; limit:number }
export interface SchedulerStatus { enabled:boolean; active_domains:number; pending_jobs:number; running_jobs:number; next_due_at:string|null; interval:number; interval_label:string; status_meaning:'schedule_eligibility' }
export interface SlaReport {
  domain:string; period_start:string; period_end:string; timezone:'Asia/Jakarta';
  uptime_pct:number|null; availability_time_pct:number|null; coverage_pct:number|null;
  downtime_secs:number; mttr_secs:number|null; mtbf_secs:number|null;
  completeness:'complete'|'partial'; incident_metrics_complete:boolean; sample_identity_complete:boolean;
  duplicate_timestamp_count:number; conflicting_timestamp_count:number; quality_reasons:string[];
}
export interface BackupArtifact { file:string; size_bytes:number; sha256:string; created_at:string; schema_version:number; restore_mode:'offline-new-database-only' }

export interface SecurityScanResult {
  domain:string; scanned_at?:string; overall_score:number|null; overall_grade:string|null;
  completeness:'complete'|'partial'; tls:Record<string,unknown>; headers:Record<string,unknown>;
  paths:Record<string,unknown>; ports:Record<string,unknown>; issues:unknown[]; evidence:Record<string,unknown>;
}
export interface SecurityJob {
  job_id:string; job_type:'security'; status:JobStatus; total:number; completed:number; failed:number;
  error_code:string|null; results:SecurityScanResult[];
}
export interface WebShieldAgent {
  id:string; name:string; status:'pending'|'online'|'offline'|'revoked';
  last_heartbeat:string|null; watch_dirs:string[]; version:string|null;
}
export type WebShieldTriageAction='fp'|'whitelist'|'acknowledge';
export interface WebShieldCredential {agent_id:string; api_key:string}
export interface WebShieldRule {
  id:string; name:string; content:string; category:string; version:number;
  is_active:boolean; validation_status:string;
}
