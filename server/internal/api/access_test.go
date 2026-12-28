package api

import (
	"net/http"
	"net/http/httptest"
	"testing"

	"div2-targeted-loot/internal/apikey"
	"div2-targeted-loot/internal/auth"
	"div2-targeted-loot/internal/loot"
	"div2-targeted-loot/internal/scanner"
)

func TestAPIKeysOpenTheLootAndNothingElse(t *testing.T) {
	store, err := loot.NewStore(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	sessions := auth.NewStore("admin", "secret")
	session, err := sessions.Login("admin", "secret")
	if err != nil {
		t.Fatal(err)
	}
	keys := apikey.NewStore(t.TempDir())
	key, err := keys.Add("bot")
	if err != nil {
		t.Fatal(err)
	}
	client := scanner.NewClient("127.0.0.1:0")
	normal := NewHandler(sessions, client, store, keys, false).Routes()
	dev := NewHandler(sessions, client, store, keys, true).Routes()

	const loot, scan = "GET /api/loot", "POST /api/scan"
	for _, tc := range []struct {
		name, endpoint, header, value string
		handler                       http.Handler
		want                          int
	}{
		{"nothing", loot, "", "", normal, 401},
		{"wrong key", loot, "X-API-Key", "div2_wrong", normal, 401},
		{"key", loot, "X-API-Key", key.APIKey, normal, 200},
		{"bearer key", loot, "Authorization", "Bearer " + key.APIKey, normal, 200},
		{"key as basic auth", loot, "Authorization", "Basic " + key.APIKey, normal, 401},
		{"session", loot, "Cookie", "session=" + session, normal, 200},
		{"stale session", loot, "Cookie", "session=gone", normal, 401},
		{"dev mode", loot, "", "", dev, 200},
		{"key cannot scan", scan, "X-API-Key", key.APIKey, normal, 401},
		{"dev mode cannot scan", scan, "", "", dev, 401},
		// Past the login check, an empty upload is a bad request.
		{"session can scan", scan, "Cookie", "session=" + session, normal, 400},
	} {
		t.Run(tc.name, func(t *testing.T) {
			method, path := "GET", "/api/loot"
			if tc.endpoint == scan {
				method, path = "POST", "/api/scan"
			}
			r := httptest.NewRequest(method, path, nil)
			if tc.header != "" {
				r.Header.Set(tc.header, tc.value)
			}
			rr := httptest.NewRecorder()
			tc.handler.ServeHTTP(rr, r)
			if rr.Code != tc.want {
				t.Fatalf("got %d, want %d: %s", rr.Code, tc.want, rr.Body.String())
			}
		})
	}
}
