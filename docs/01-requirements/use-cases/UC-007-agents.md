# UC-007 · WebShield findings

> Document type • Use case | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Module design](../../02-architecture/LLD/LLD-agents.md) · [API reference](../../03-technical/api-documentation.md)

**Actor** • Linux agent. Store file observations for review by operators.

## Preconditions

Register the agent and provide its key and approved watch roots.

## Main flow

1. Send the finding with an event ID.
2. Validate the event at the Hub and check the response on the agent.
3. Review accepted findings in WebShield.

## Exceptions and rules

When the Hub is unavailable, inspect the local queue. Check key status if the Hub denies access. See [FR-007](../SRS.md#fr-007) and [component C-007](../../02-architecture/HLD.md#c-007).
