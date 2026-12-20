# Security

Report suspected vulnerabilities through [GitHub private vulnerability reporting](https://github.com/Kiborgik/parallel-thinking-mcp/security/advisories/new).
Include the version, operating system, impact and a minimal example using synthetic data.
Do not post a public reproducer containing credentials, session handles, real notes or databases.
The latest published version receives security fixes.

The service is designed for a trusted single-user machine. It listens on loopback.
The Host and Origin checks do not authenticate local processes. Local management endpoints
can expose active records. Keep the port private and do not forward it to a network.

Live session handles grant access to the corresponding record. Treat them as sensitive.
The optional seven-day SQLite archive contains submitted text and references. Compression
provides no encryption. Protect the account and disk accordingly. Your MCP client can keep its own logs.
See [storage locations and removal](../docs/usage.md#privacy-and-history).
