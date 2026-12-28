# Makefile for the Division 2 targeted-loot stack
#   map_engine/  Rust scan engine (replaces the old Python sidecar)
#   server/      Go HTTP API (auth, scanning, daily loot storage, icon assets)

GO              ?= go
CARGO           ?= cargo
SERVER_DIR      ?= server
ENGINE_DIR      ?= map_engine
BIN_DIR         ?= $(SERVER_DIR)/bin
API_BIN         ?= bin/div2-api
CONTAINER_NAME  ?= div2-targeted-loot-api
COMPOSE_PROJECT ?= map-engine
DOCKER_COMMAND  ?= /bin/sh
ENGINE_ADDR     ?= 127.0.0.1:8820
VERSION         ?= $(shell git describe --tags --always --dirty 2>/dev/null || echo dev)
LDFLAGS         := -s -w -X main.version=$(VERSION)

.PHONY: help build run api-key tidy fmt vet test test-cover check clean \
        engine-build engine-run engine-test \
        docker-build up down restart logs logs-api logs-engine ps console \
        docker-scope docker-clean docker-purge

help:
	@echo "Division 2 targeted-loot - Available Commands"
	@echo "============================================="
	@echo "  make build           - Build the Go api binary into $(BIN_DIR)/"
	@echo "  make run             - Run the API from source (needs a local engine)"
	@echo ""
	@echo "API keys (append DOCKER=1 for the Docker stack):"
	@echo "  make api-key add NAME=my-bot     - Create a key and print it"
	@echo "  make api-key remove NAME=my-bot  - Delete a key"
	@echo "  make api-key list                - Show every key"
	@echo ""
	@echo "  make engine-build    - Build the Rust scan engine (release, --features serve)"
	@echo "  make engine-run      - Run the scan engine on $(ENGINE_ADDR)"
	@echo ""
	@echo "  make fmt             - gofmt every Go package"
	@echo "  make vet             - go vet every Go package"
	@echo "  make test            - Run the Go test suite"
	@echo "  make engine-test     - Run the Rust test suite"
	@echo "  make check           - fmt + vet + test"
	@echo "  make tidy            - go mod tidy"
	@echo "  make clean           - Remove build output"
	@echo ""
	@echo "Docker:"
	@echo "  make docker-build    - Build both images"
	@echo "  make up              - Start the stack in the background"
	@echo "  make down            - Stop and remove containers (keeps images/volumes)"
	@echo "  make restart         - Restart the stack"
	@echo "  make docker-scope    - List what belongs to this project (safe, read-only)"
	@echo "  make docker-clean    - down + remove images this project built"
	@echo "  make docker-purge    - docker-clean + the loot-data volume (destructive)"
	@echo "  make logs            - Follow both service logs"
	@echo "  make ps              - Show container status"
	@echo "  make console         - Shell into the api container"

## -------- local (no containers) --------

build:
	@mkdir -p $(BIN_DIR)
	cd $(SERVER_DIR) && $(GO) build -trimpath -ldflags="$(LDFLAGS)" -o $(API_BIN) ./cmd/server
	@echo "Built $(BIN_DIR)/div2-api (version $(VERSION))"

run:
	cd $(SERVER_DIR) && DIV2_SIDECAR_ADDR=$(ENGINE_ADDR) $(GO) run ./cmd/server

# make api-key add NAME=my-bot | make api-key remove NAME=my-bot | make api-key list
# Works on the local data folder, or on the running Docker stack with DOCKER=1.
ifeq ($(firstword $(MAKECMDGOALS)),api-key)
API_KEY_ACTION := $(wordlist 2,$(words $(MAKECMDGOALS)),$(MAKECMDGOALS))
# Only from the command line: some systems set NAME in the environment.
API_KEY_NAME   := $(if $(filter command,$(firstword $(origin NAME))),$(NAME))
ifeq ($(filter add remove list,$(API_KEY_ACTION)),)
$(error usage: make api-key add NAME=my-bot | make api-key remove NAME=my-bot | make api-key list)
endif
ifneq ($(words $(API_KEY_ACTION)),1)
$(error give one action and pass the name as NAME=my-bot)
endif
ifneq ($(API_KEY_ACTION),list)
ifeq ($(strip $(API_KEY_NAME)),)
$(error which key? make api-key $(API_KEY_ACTION) NAME=my-bot)
endif
endif
# The action is an argument, not a target of its own.
.PHONY: $(API_KEY_ACTION)
$(API_KEY_ACTION):
	@:
endif

api-key:
	@$(if $(DOCKER),docker compose exec api server,cd $(SERVER_DIR) && $(GO) run ./cmd/server) \
		apikey $(API_KEY_ACTION) $(if $(API_KEY_NAME),"$(API_KEY_NAME)")

engine-build:
	cd $(ENGINE_DIR) && $(CARGO) build --release --features serve
	@echo "Built $(ENGINE_DIR)/target/release/map-engine"

engine-run:
	cd $(ENGINE_DIR) && $(CARGO) run --release --features serve -- --serve $(ENGINE_ADDR)

engine-test:
	cd $(ENGINE_DIR) && $(CARGO) test --features serve

tidy:
	cd $(SERVER_DIR) && $(GO) mod tidy

fmt:
	cd $(SERVER_DIR) && $(GO) fmt ./...

vet:
	cd $(SERVER_DIR) && $(GO) vet ./...

test:
	cd $(SERVER_DIR) && $(GO) test ./...

test-cover:
	cd $(SERVER_DIR) && $(GO) test -coverprofile=coverage.out ./...
	cd $(SERVER_DIR) && $(GO) tool cover -html=coverage.out -o coverage.html
	@echo "Coverage report written to $(SERVER_DIR)/coverage.html"

check: fmt vet test

clean:
	@rm -rf $(BIN_DIR) $(SERVER_DIR)/coverage.out $(SERVER_DIR)/coverage.html
	@echo "Build output removed"

## -------- docker --------

docker-build:
	docker compose build

up:
	docker compose up -d

down:
	docker compose down

restart:
	docker compose restart

# Read-only: shows exactly what this compose project owns before any teardown.
docker-scope:
	@echo "== containers =="
	@docker ps -a --filter label=com.docker.compose.project=$(COMPOSE_PROJECT) \
		--format 'table {{.Names}}\t{{.Image}}\t{{.Status}}'
	@echo ""
	@echo "== images =="
	@docker compose images
	@echo ""
	@echo "== volumes =="
	@docker volume ls --filter label=com.docker.compose.project=$(COMPOSE_PROJECT)

# As down, plus the images this project built. Use after a Dockerfile change.
docker-clean:
	docker compose down --rmi local --remove-orphans

# As docker-clean, plus the loot-data volume. This DELETES stored daily loot.
docker-purge:
	docker compose down --rmi local --remove-orphans --volumes

logs:
	docker compose logs -f --tail=100

logs-api:
	docker compose logs -f --tail=100 api

logs-engine:
	docker compose logs -f --tail=100 map-engine

ps:
	docker compose ps

console:
	docker exec -it $(CONTAINER_NAME) $(DOCKER_COMMAND)

.DEFAULT_GOAL := help
