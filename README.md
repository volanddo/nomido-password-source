# Nomidocloud Password

[Nomidocloud Password](https://github.com/volanddo/nomido-password-source) server and web vault. This repository is the complete corresponding source of the container image `ghcr.io/volanddo/nomido-password-server` with the same tag.

Licensed under `AGPL-3.0-only` (see `LICENSE.txt`). Modified from Vaultwarden (AGPL-3.0); see `UPSTREAM.md` for the exact upstream version and the list of changes. Based on Vaultwarden (AGPL-3.0) and Bitwarden (GPL-3.0); not affiliated with or endorsed by Bitwarden Inc. Please do not use the Vaultwarden or Bitwarden channels for support.

## Layout

- `backend/` — server
- `web/` — web vault
- `backend/docker/` — image build files

## Build

From the repository root (using `v1.0.3` as an example tag):

```bash
docker build -f backend/Dockerfile --build-arg VW_VERSION=v1.0.3 --build-arg WEB_BUILD_ID=v1.0.3 -t nomido-password-server .
```

## Tests

- Backend suite (with the `sqlite` feature): `cargo +1.99.1 test -q --manifest-path backend/Cargo.toml --features sqlite`
- Web vault suite: `npm --prefix web test`

## Details

- Binary and crate name: `nomidocloud-password` (log targets use `nomidocloud_password::`).
- Configuration is documented in `.env.template`. The option names are unchanged from upstream, and the repository reference points to the public source repository.
- Contact: `contact@nomidocloud.com`.
