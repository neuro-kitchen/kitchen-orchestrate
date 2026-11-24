# Security policy

## Reporting a vulnerability

Please report it privately, not in a public issue: open a
[security advisory](https://github.com/neuro-kitchen/kitchen-orchestrate/security/advisories/new) on this
repository. Include what is affected (crate, Python package, command line, app), the version, and
how to reproduce it.

You will get an answer within a week. Fixes are released as a new version and described in the
advisory and the [CHANGELOG](CHANGELOG.md).

## Supported versions

orch is in early development (0.0.x): only the latest release receives fixes.

## Scope

Of particular interest: the commands orch starts (`orch tool add` registers a command line; whoever
can write to the database can make workers run it), the paths tools report (a run's outputs must
stay in its staging folder), the store's guarantee that committed artifacts never change, and the
database's credentials (`ORCH_DATABASE_URL`).
