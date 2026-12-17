# The image of `ledgerd` for one machine (M7, task 7c; design m7-shared-services.md, "Task 7c in detail").
# scripts/install makes it from the binaries built on this machine, which it puts beside this file in the build's
# context. Nothing is downloaded when it is made but this base, pinned by its digest.
FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
RUN useradd --system --uid 7460 --no-create-home --home-dir /nonexistent --shell /usr/sbin/nologin ledger
COPY ledgerd tql /usr/local/bin/
# every address of this container, port 7460: taken only inside a container (serve::listen_address); the install
# publishes the port on 127.0.0.1 alone
ENV LEDGER_LISTEN=container:7460
EXPOSE 7460
# the install runs it as the user who installed it; on its own, as a user of its own, never root
USER ledger
ENTRYPOINT ["/usr/local/bin/ledgerd"]
CMD ["serve"]
