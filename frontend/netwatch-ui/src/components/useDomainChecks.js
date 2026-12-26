import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";

export function useObservationPage(domain, checkedAt, offset, pageSize) {
  const [history, setHistory] = useState(null);
  useEffect(() => {
    if (offset === null) return;
    const controller = new AbortController();
    api
      .getHistory(domain, pageSize, {
        offset,
        with_total: true,
        signal: controller.signal,
      })
      .then((data) => {
        if (!controller.signal.aborted)
          setHistory({
            domain,
            offset,
            checkedAt,
            data: data.results || [],
            total: data.total,
          });
      })
      .catch((error) => {
        if (!controller.signal.aborted)
          setHistory({
            domain,
            offset,
            checkedAt,
            data: null,
            error: error.message,
          });
      });
    return () => controller.abort();
  }, [domain, checkedAt, offset, pageSize]);

  return offset !== null &&
    history?.domain === domain &&
    history.offset === offset &&
    history.checkedAt === checkedAt
    ? history
    : null;
}

export function useDiagnostics(domain) {
  const [diagnostic, setDiagnostic] = useState({ busy: false });
  const diagnosticRequest = useRef(null);
  useEffect(() => () => diagnosticRequest.current?.abort(), [domain]);

  async function runDiagnostics() {
    const controller = new AbortController();
    diagnosticRequest.current?.abort();
    diagnosticRequest.current = controller;
    let jobId = diagnostic.resumeId;
    setDiagnostic({ busy: true });
    try {
      if (!jobId) {
        const job = await api.quickDiagnostics(domain, { signal: controller.signal });
        jobId = job.job_id;
      }
      const finished = await api.waitForJob(jobId, { signal: controller.signal });
      if (!controller.signal.aborted)
        setDiagnostic({ busy: false, result: finished.result });
    } catch (error) {
      if (!controller.signal.aborted)
        setDiagnostic({
          busy: false,
          error: error.job?.error_code || error.message,
          resumeId: jobId && !["JOB_FAILED", "JOB_CANCELLED"].includes(error.code) ? jobId : undefined,
        });
    }
  }

  return { diagnostic, runDiagnostics };
}
