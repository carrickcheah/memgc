.PHONY: help down run up web build test typecheck clean

# Local dev ports
#   7676 — agentgc-ui Rust server (axum, serves /api + embedded SPA)
#   5173 — Vite dev server (React hot reload, proxies /api → :7676)
#   4000 — webpages/ static marketing site (in-browser Babel, no build step)
RUST_PORT=7676
VITE_PORT=5173
WEB_PORT=4000

DEMO_DB=/tmp/agentgc-demo.db
STORAGE=sqlite://$(DEMO_DB)?mode=rwc

help:
	@echo "agentgc — local dev commands"
	@echo ""
	@echo "  make run         Bounce ports (down) then start Rust UI (:7676) + Vite (:5173). Ctrl+C stops both."
	@echo "  make web         Serve webpages/ marketing site at http://127.0.0.1:4000"
	@echo "  make down        Kill anything listening on :7676, :5173, :4000"
	@echo "  make up          Same as 'run' (no implicit down)"
	@echo "  make build       Build the Rust workspace + React SPA"
	@echo "  make test        cargo test in rust-now/"
	@echo "  make typecheck   cargo check + tsc -b for the SPA"
	@echo "  make clean       Remove demo DB + SPA build artifacts"

down:
	@echo ">>> killing ports :$(RUST_PORT), :$(VITE_PORT), :$(WEB_PORT)"
	@kill -9 $$(lsof -ti tcp:$(RUST_PORT)) 2>/dev/null || true
	@kill -9 $$(lsof -ti tcp:$(VITE_PORT)) 2>/dev/null || true
	@kill -9 $$(lsof -ti tcp:$(WEB_PORT)) 2>/dev/null || true

web:
	@kill -9 $$(lsof -ti tcp:$(WEB_PORT)) 2>/dev/null || true
	@echo ">>> webpages → http://127.0.0.1:$(WEB_PORT)  —  Ctrl+C to stop"
	@cd webpages && python3 -m http.server $(WEB_PORT) --bind 127.0.0.1

up:
	@echo ">>> rust-ui → http://127.0.0.1:$(RUST_PORT)  |  vite → http://127.0.0.1:$(VITE_PORT)  —  Ctrl+C stops both"
	@trap 'kill 0 2>/dev/null' INT TERM EXIT; \
	 (cd rust-now && cargo run --release -p agentgc-ui -- --storage "$(STORAGE)" --port $(RUST_PORT)) & \
	 (cd rust-now/agentgc-ui/ui && bun run dev --port $(VITE_PORT)) & \
	 wait

run: down up

build:
	cd rust-now/agentgc-ui/ui && bun install && bun run build
	cd rust-now && cargo build --release

test:
	cd rust-now && cargo test

typecheck:
	cd rust-now && cargo check --all-targets
	cd rust-now/agentgc-ui/ui && bun run tsc -b

clean:
	rm -f $(DEMO_DB)
	rm -rf rust-now/agentgc-ui/static/assets
	rm -rf rust-now/agentgc-ui/ui/node_modules
