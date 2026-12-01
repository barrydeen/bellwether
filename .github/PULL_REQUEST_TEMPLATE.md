## Summary

Briefly describe the changes in this pull request and link any related issues (`Closes #...`).

## Type of Change

- [ ] Bug fix (non-breaking change fixing an issue)
- [ ] New feature (non-breaking change adding functionality)
- [ ] Financial data / valuation model improvement
- [ ] Documentation / packaging (Docker, LXC, README)
- [ ] Refactoring or tests

## Verification Checklist

- [ ] `cd backend && cargo test` passes cleanly
- [ ] `cd backend && cargo build --bin bellwether-server` succeeds with zero warnings
- [ ] `cd frontend && npm run check && npm run build` passes cleanly
- [ ] No secrets, `.env` files, SQLite databases, or private LAN IPs are included
- [ ] Documentation (`.env.example`, `README.md`, `CHANGELOG.md`) updated if configuration or APIs changed

## Screenshots (if UI changed)

Attach before/after screenshots for any frontend changes.
