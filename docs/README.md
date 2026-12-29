# AppMon documentation

> Document type • Documentation portal | Status • Draft | Owner • [TBD — confirm with team]
>
> Updated • December 29, 2026 | Source revision • `4c4cd83`
>
> Related documents • [Glossary](glossary.md) · [Project overview](../README.md)

## Start with your task

| Goal | Start here | Continue with |
|---|---|---|
| Run AppMon | [Installation](03-technical/deployment-guide.md) | [Troubleshooting](03-technical/sop/SOP-diagnosis.md) |
| Respond to an outage | [User guides](03-technical/user-guide/README.md) | [Flowcharts](01-requirements/flowcharts/README.md) |
| Review requirements | [BRD](01-requirements/BRD.md) and [SRS](01-requirements/SRS.md) | [Use cases](01-requirements/use-cases/README.md) |
| Change a feature | [HLD](02-architecture/HLD.md) and [LLD](02-architecture/LLD/README.md) | [API](03-technical/api-documentation.md) and [integrations](02-architecture/api-integration.md) |
| Explore data | [ERD](01-requirements/ERD.md) and [dictionary](01-requirements/data-dictionary.md) | [SQL schema](02-architecture/database-schema.md) |
| Prepare a release | [Operating procedures](03-technical/sop/README.md) | [Recovery](03-technical/sop/SOP-recovery.md) |

## Index

- [Requirements and data](01-requirements/README.md)
- [Architecture and implementation](02-architecture/README.md)
- [Technical reference and operations](03-technical/README.md)
- [Glossary](glossary.md)
- [OFI roadmap](OFI-ROADMAP.md) records project history. Its archive references point to revisions before the cleanup.

## Keeping the documentation current

The technical documents refer to code revision `4c4cd83` and a catalog built from 66 migrations in an isolated database. For API changes, check the method, path, and handler against the [Rust router](../backend/src/app.rs). After database changes, review the ERD, data dictionary, and SQL schema together.

Draft documents await service owner review. [TBD — confirm with team] identifies decisions that need team input.
