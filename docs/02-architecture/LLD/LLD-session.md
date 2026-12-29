# Account access · auth

> Document type • Low-level design for developers | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Documentation](../../README.md) · [Glossary](../../glossary.md) · [Index](README.md) · [Use case](../../01-requirements/use-cases/UC-001-session.md) · [Schema](../database-schema.md)

## Code path

[backend/src/auth.rs](../../../backend/src/auth.rs#L1274) maps `POST /auth/login` to [`login`](../../../backend/src/auth.rs#L509). [Component C-001](../HLD.md#c-001) implements [FR-001](../../01-requirements/SRS.md#fr-001).

## Interaction

```mermaid
sequenceDiagram
    participant A as User
    participant R as Router
    participant M as auth
    A->>R: POST /auth/login
    R->>M: login
    alt Preconditions met
        M-->>A: Session token
    else Request fails
        M-->>A: Error response
    end
```

## Expected behavior

Have an active account and access to the second factor if enabled. Validate the credentials, create a session, and return a token with its expiration and account role. Check the current identity using /auth/me.

**Edge cases.** On failure, discard the token. Ask the user to sign in again when the session expires.

Related data • [users](../../01-requirements/data-dictionary.md#users) · [auth_sessions](../../01-requirements/data-dictionary.md#auth_sessions) · [admin_mfa](../../01-requirements/data-dictionary.md#admin_mfa).

[Module endpoints](../../03-technical/api-documentation.md#auth)

## Implementation and regression checks

login_accepted checks account status and authorization revision. It signs a token containing the session ID and writes the factor, sign-in time, and expiration to auth_sessions before commit. Login also removes sessions for that account older than 30 days. Token lifetime is independent of this cleanup. AuthService accepts ttl_seconds from 60 to 3,600. Test an authorization revision change between account lookup and session creation.
