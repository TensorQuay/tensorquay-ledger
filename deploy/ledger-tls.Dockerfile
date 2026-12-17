# The proxy in front of ledgerd (M7, task 10a; decision 0014): Caddy, pinned, speaking TLS 1.3 with the hybrid key
# exchange only. The image's own binary carries a file capability to bind ports below 1024, and a binary that asks for
# a capability cannot start in a container that has none; this one binds 8443, so the binary is copied plain, which
# drops the capability. Its data, the certificate authority, lives in /data (the image's own setting), a volume, so the
# rest of the file system stays read-only; the install's settings tell it to save no copy of its settings and to put
# its root in no trust store of the container's.
FROM caddy:2.10-alpine@sha256:4c6e91c6ed0e2fa03efd5b44747b625fec79bc9cd06ac5235a779726618e530d
RUN cp /usr/bin/caddy /tmp/caddy && mv /tmp/caddy /usr/bin/caddy
EXPOSE 8443
