# UC-001 · Account access

> Document type • Use case | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Module design](../../02-architecture/LLD/LLD-session.md) · [API reference](../../03-technical/api-documentation.md)

**Actor** • User. Restrict access to authenticated accounts and enforce assigned roles.

## Preconditions

Have an active account and access to the second factor if enabled.

## Main flow

1. Enter your username, password, and second-factor code when prompted.
2. Validate the credentials, create a session, and return a token with its expiration and account role.
3. Check the current identity using /auth/me.

## Exceptions and rules

On failure, discard the token. Ask the user to sign in again when the session expires. See [FR-001](../SRS.md#fr-001) and [component C-001](../../02-architecture/HLD.md#c-001).
