# Security policy

## Reporting a vulnerability

Please do not open a public issue for a security problem. Report it privately
through GitHub: open the repository's **Security** tab and choose **Report a
vulnerability**.

Include what you found, how to reproduce it, and which version or commit you
tested. I will acknowledge the report within a few days, keep you posted while
I work on a fix, and credit you in the release notes if you want that.

## Supported versions

Only the latest commit of the default branch is supported. Fixes are not
backported.

## What counts

Anything that lets someone read or change data they should not reach, take over
an account, run code on the server, or learn a secret. Weaknesses in a
dependency are tracked with `cargo deny` (see `deny.toml`), which lists the
advisories that are known and why each one is ignored for now.
