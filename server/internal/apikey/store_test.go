package apikey

import (
	"errors"
	"os"
	"testing"
)

func valid(t *testing.T, s *Store, key string) bool {
	t.Helper()
	ok, err := s.Valid(key)
	if err != nil {
		t.Fatal(err)
	}
	return ok
}

func TestAddAndRemove(t *testing.T) {
	dir := t.TempDir()
	// Two stores on one file: the running server and the command line.
	server, cli := NewStore(dir), NewStore(dir)
	if valid(t, server, "anything") || valid(t, server, "") {
		t.Fatal("no key should be valid before one is added")
	}
	bot, err := cli.Add(" bot ")
	if err != nil {
		t.Fatal(err)
	}
	site, err := cli.Add("site")
	if err != nil {
		t.Fatal(err)
	}
	if bot.Name != "bot" || bot.APIKey == site.APIKey {
		t.Fatalf("unexpected keys: %+v, %+v", bot, site)
	}
	if !valid(t, server, bot.APIKey) || !valid(t, server, site.APIKey) {
		t.Fatal("the server should accept new keys without a restart")
	}
	if valid(t, server, "bot") || valid(t, server, bot.APIKey+"0") || valid(t, server, "") {
		t.Fatal("only the exact key should be valid")
	}
	if _, err := cli.Add("bot"); !errors.Is(err, ErrExists) {
		t.Fatalf("duplicate name: %v", err)
	}
	if _, err := cli.Add("  "); err == nil {
		t.Fatal("an empty name should be refused")
	}
	if err := cli.Remove("bot"); err != nil {
		t.Fatal(err)
	}
	if valid(t, server, bot.APIKey) || !valid(t, server, site.APIKey) {
		t.Fatal("exactly the removed key should stop working")
	}
	if err := cli.Remove("bot"); !errors.Is(err, ErrNotFound) {
		t.Fatalf("removing a missing key: %v", err)
	}
}

func TestDamagedFileIsAnErrorAndIsKept(t *testing.T) {
	s := NewStore(t.TempDir())
	if err := os.WriteFile(s.Path(), []byte("not json"), 0o600); err != nil {
		t.Fatal(err)
	}
	if ok, err := s.Valid("x"); ok || err == nil {
		t.Fatalf("got %v, %v", ok, err)
	}
	if _, err := s.Add("bot"); err == nil {
		t.Fatal("adding to a damaged file should fail")
	}
	if data, _ := os.ReadFile(s.Path()); string(data) != "not json" {
		t.Fatal("the damaged file was overwritten")
	}
}
