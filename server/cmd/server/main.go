package main

import (
	"fmt"
	"log"
	"net/http"
	"os"

	"div2-targeted-loot/internal/api"
	"div2-targeted-loot/internal/apikey"
	"div2-targeted-loot/internal/auth"
	"div2-targeted-loot/internal/config"
	"div2-targeted-loot/internal/loot"
	"div2-targeted-loot/internal/scanner"
	"div2-targeted-loot/web"
)

// version is injected at build time via -ldflags "-X main.version=...".
var version = "dev"

func main() {
	cfg, err := config.Load()
	if err != nil {
		log.Fatal(err)
	}

	keyStore := apikey.NewStore(cfg.DataDir())
	if args := os.Args[1:]; len(args) > 0 {
		err := fmt.Errorf("unknown command %q\n%s", args[0], apiKeyUsage)
		if args[0] == "apikey" {
			err = runAPIKey(args[1:], keyStore, os.Stdout)
		}
		if err != nil {
			fmt.Fprintln(os.Stderr, err)
			os.Exit(1)
		}
		return
	}

	authStore := auth.NewStore(cfg.Username(), cfg.Password())
	scanClient := scanner.NewClient(cfg.SidecarAddr())
	lootStore, err := loot.NewStore(cfg.DataDir())
	if err != nil {
		log.Fatal(err)
	}
	handler := api.NewHandler(authStore, scanClient, lootStore, keyStore, cfg.DevMode())

	mux := http.NewServeMux()
	mux.Handle("/api/", handler.Routes())
	// Loot icon images referenced by scan results (asset URLs like
	// /assets/division2/<group>/<icon>.png) are served from the vendored
	// asset library so the URLs resolve without hitting the sidecar.
	mux.Handle("/assets/", http.StripPrefix("/assets/", http.FileServer(http.Dir(cfg.AssetsDir()))))
	mux.Handle("GET /loot-preview", web.Page("loot-preview.html"))
	mux.Handle("/", web.Handler())

	source := "environment"
	if cfg.HasFile() {
		source = ".env + environment"
	}
	log.Printf("div2-targeted-loot %s listening on %s (sidecar %s, data %s, config: %s)",
		version, cfg.ListenAddr(), cfg.SidecarAddr(), cfg.DataDir(), source)
	if cfg.DevMode() {
		log.Print("DIV2_DEV_MODE is on: /api/loot is open to everyone, no API key needed")
	}
	if err := http.ListenAndServe(cfg.ListenAddr(), mux); err != nil {
		log.Fatal(err)
	}
}
