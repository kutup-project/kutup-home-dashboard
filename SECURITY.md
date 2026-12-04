# Security policy

## Reporting a vulnerability

Please do not open a public issue for a security problem. Report it privately through GitHub:
on the repository page open **Security → Report a vulnerability**
(<https://github.com/kutup-project/kutup-home-dashboard/security/advisories/new>). This opens a private
advisory that only the maintainer can see.

Useful in a report: the version or commit, the configuration that matters, and the steps or the
request that show the problem.

## Scope

kutup-home is read-only and has no sign-in by design: anyone who can reach its port can see the
configured service names, addresses and their state. That is expected and not a vulnerability;
put it behind a reverse proxy or VPN. Of interest is anything beyond that, for example a request
that makes the server read files outside `static_dir`, contact addresses that are not in the
configuration, or run code.

Only the latest commit on the main branch is supported; there are no maintained older versions.
