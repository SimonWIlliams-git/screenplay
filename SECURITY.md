# Security Policy

## Reporting a Vulnerability
Screenplay runs locally with zero accounts and zero telemetry. Outbound HTTPS is strictly limited to signed GitHub Release update checks and on-demand open-source Hunspell dictionary downloads. If you discover a security vulnerability (for example, in XML/DOCX/PDF parsing, file path handling, or WebView CSP configuration), please **do not** open a public issue with exploit details.

Instead, report it privately via GitHub's **Security Advisories** tab ("Report a vulnerability") on this repository. Include:
- Affected version and operating system
- Steps to reproduce or minimal sample input file
- Potential impact

We will acknowledge reports promptly and release a patched version as soon as possible.
