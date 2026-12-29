# Security

IPShift is built for managing your own router on your local LAN. Router passwords are encrypted locally with Windows DPAPI (current user scope), PPPoE credentials from router pages are never kept or logged, and only public IP lookups contact external endpoints (`1.1.1.1` / `1.0.0.1`).

## Reporting an Issue

Please do not open a public issue for security vulnerabilities. Use GitHub's **Private Vulnerability Reporting** under the Security tab, include steps to reproduce, and redact any personal data.

## Redacting Logs Before Sharing

`%LOCALAPPDATA%\CleanChangeIP\changeip.log` never logs passwords, cookies, or tokens, but it does record Public IPs and internal ISP WAN IPs. Redact any Public IP, MAC address, serial number, cookie, token, or credential before attaching logs or captures to a public issue.
