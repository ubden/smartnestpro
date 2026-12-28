# Code signing policy

**Status: packages are not signed yet.** Windows may show an "unknown publisher" warning and macOS asks for confirmation on first start. Checksums are published in `SHA256SUMS.txt` with each release, and each package has a [build provenance attestation](https://docs.github.com/actions/security-for-github-actions/using-artifact-attestations) that ties it to the commit it was built from:

```
gh attestation verify SmartNestPro_1.0.0_x64-setup.exe --repo ubden/smartnestpro
```

We have applied to the SignPath Foundation and are waiting for the answer. If the application is accepted, the following applies and this page will say so:

> Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/)

## Roles

- Committers and reviewers: [ubden](https://github.com/ubden), [ck-cankurt](https://github.com/ck-cankurt)
- Approvers: [ubden](https://github.com/ubden)

Changes from people who are not committers are reviewed by a team member before they are merged. Every signing request is approved by hand. Every team member is required to use multi-factor authentication for GitHub and SignPath.

## What is signed

Only programs built by this repository's GitHub Actions workflow [`paket.yml`](.github/workflows/paket.yml) from a tagged commit. These are the application, the `snp` command line tool, the `snp-saw` cutting solver, which the workflow compiles from the PackingSolver source, and the setup program. Upstream components inside the packages (Dunnock, the WebView2 installer) are included as they are and are not signed by us.

## Privacy policy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. If the user turns on update checks, the program asks GitHub for the latest version number; [GitHub's privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement) applies to that request. See [terms of use](docs/TERMS.md#privacy).
