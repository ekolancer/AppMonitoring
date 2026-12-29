# AppMon business requirements

> Document type • BRD for process owners | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../README.md) · [Glossary](../glossary.md) · [Index](README.md) · [Requirements specification](SRS.md)

## Purpose and scope

AppMon helps teams monitor domains, respond to outages, and review service history. The requirements below describe capabilities observed in the software. Business priorities, process owners, investment rationale, success targets, and formal approval are [TBD — confirm with team].

Users review results and respond to incidents. Administrators also manage monitoring targets and backups. Linux agents submit file findings. The code does not identify the accountable organization.

## Business needs

### BR-001

**Account access.** Restrict access to authenticated accounts and enforce assigned roles. [FR-001](SRS.md#fr-001)

### BR-002

**Domain inventory.** Decide which services participate in monitoring. [FR-002](SRS.md#fr-002)

### BR-003

**On-demand checks.** Check the current state of a service before its next scheduled observation. [FR-003](SRS.md#fr-003)

### BR-004

**Incident acknowledgement.** Show who has taken responsibility for a reported outage. [FR-004](SRS.md#fr-004)

### BR-005

**Service availability.** Compare measured availability with observation coverage. [FR-005](SRS.md#fr-005)

### BR-006

**AppMon backups.** Keep a verifiable copy of application data for recovery. [FR-006](SRS.md#fr-006)

### BR-007

**WebShield findings.** Store file observations for review by operators. [FR-007](SRS.md#fr-007)

### BR-008

**PDF export.** Share monitoring summaries outside the application. [FR-008](SRS.md#fr-008)
