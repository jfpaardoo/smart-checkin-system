# Security Policy

## Supported Versions

Currently, only the latest active release branch receives security patches and updates.

| Version | Supported          |
| ------- | ------------------ |
| 1.7.x   | :white_check_mark: |
| < 1.7.0 | :x:                |

---

## Reporting a Vulnerability

We take the security of **Smart Check-in System (Distribution Academy)** seriously. If you believe you have found a security vulnerability, please do **NOT** open a public issue.

### How to Report:
1. **GitHub Private Vulnerability Reporting (Preferred)**:
   - Navigate to the [Security tab](https://github.com/jfpaardoo/smart-checkin-system/security) of this repository.
   - Click on **Advisories** $\rightarrow$ **Report a vulnerability** to open a private disclosure discussion with the maintainers.
2. **Direct Contact**:
   - Alternatively, you can contact the project maintainers directly via email with the prefix `[SECURITY VULNERABILITY]` in the subject.

### What to Include in Your Report:
- A detailed description of the vulnerability and its potential impact.
- Step-by-step instructions or Proof of Concept (PoC) to reproduce the issue.
- Relevant logs, request/response headers, or code snippets.
- Any suggestions for remediation or mitigation.

---

## Response Timeline & Process

- **Initial Acknowledgment**: Within 48–72 hours of receiving your report.
- **Triage & Assessment**: We will assess the severity and impact, verifying the findings.
- **Remediation & Patching**: A security fix will be prepared, tested, and released.
- **Public Disclosure**: Once the fix is released, a GitHub Security Advisory (GHSA) will be published with proper credit attributed to the reporter (unless you prefer to remain anonymous).

---

## Security Practices Implemented

- **Authentication & Authorization**: Stateless JWT with secure HTTP-only cookies, WebAuthn / Passkeys, and Role-Based Access Control (RBAC).
- **Two-Factor Authentication (2FA)**: Time-based One-Time Password (TOTP) support with encrypted secrets.
- **Audit Logging**: Cryptographic tamper-evident hash chaining (SHA-256 + HMAC) for audit trails.
- **Automated Scanning**: Continuous CI/CD security scanning using CodeQL, Trivy, Gitleaks, and Dependabot.

### Known Upstream EOL / Non-Reachable Advisories

- **Spring Boot `3.5.16` / Spring Framework `6.2.19`**: `3.5.16` is the final open-source release of the Spring Boot `3.5.x` line (OSS support ended June 30, 2026; `6.2.20+` patches are commercial-only). Upstream advisories `CVE-2026-47884` (`XsltView`), `CVE-2026-47890`, `CVE-2026-59313` (SSE view fragments / `ServerResponse.sse`), and `CVE-2026-59281` (`EscapedErrors` XSS) are documented in `.trivyignore` as non-reachable because the application uses a React SPA with JSON REST APIs and STOMP over WebSocket, and does not use `XsltView`, SSE view/functional endpoints, or MVC HTML binding via `EscapedErrors` (Thymeleaf is used solely for outgoing email formatting). Long-term remediation is tracked for a future major upgrade to Spring Boot `4.x`.
