// Package apikey keeps the API keys that give read access to the loot, in a
// JSON file next to the daily loot.
package apikey

import (
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"time"
)

const (
	fileName  = "api_keys.json"
	keyPrefix = "div2_"
)

var (
	ErrExists   = errors.New("an API key with this name already exists")
	ErrNotFound = errors.New("no API key with this name")
)

// Key is one named API key.
type Key struct {
	Name      string    `json:"name"`
	APIKey    string    `json:"api_key"`
	CreatedAt time.Time `json:"created_at"`
}

// Store reads and writes the key file. Nothing is cached: the command line
// changes the file from another process, and a removed key must stop working
// at once.
type Store struct {
	path string
	mu   sync.Mutex
}

func NewStore(dir string) *Store {
	return &Store{path: filepath.Join(dir, fileName)}
}

// Path is where the keys are stored.
func (s *Store) Path() string { return s.path }

// Add creates a random key under a new name.
func (s *Store) Add(name string) (Key, error) {
	name = strings.TrimSpace(name)
	if name == "" {
		return Key{}, errors.New("the name of an API key cannot be empty")
	}
	s.mu.Lock()
	defer s.mu.Unlock()

	keys, err := s.read()
	if err != nil {
		return Key{}, err
	}
	for _, k := range keys {
		if k.Name == name {
			return Key{}, ErrExists
		}
	}
	secret := make([]byte, 32)
	if _, err := rand.Read(secret); err != nil {
		return Key{}, fmt.Errorf("generate API key: %w", err)
	}
	key := Key{
		Name:      name,
		APIKey:    keyPrefix + hex.EncodeToString(secret),
		CreatedAt: time.Now().UTC().Truncate(time.Second),
	}
	return key, s.write(append(keys, key))
}

// Remove deletes the key with this name.
func (s *Store) Remove(name string) error {
	name = strings.TrimSpace(name)
	s.mu.Lock()
	defer s.mu.Unlock()

	keys, err := s.read()
	if err != nil {
		return err
	}
	for i, k := range keys {
		if k.Name == name {
			return s.write(append(keys[:i], keys[i+1:]...))
		}
	}
	return ErrNotFound
}

// List returns every key, oldest first.
func (s *Store) List() ([]Key, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.read()
}

// Valid reports whether apiKey is one of the stored keys.
func (s *Store) Valid(apiKey string) (bool, error) {
	if apiKey == "" {
		return false, nil
	}
	keys, err := s.List()
	if err != nil {
		return false, err
	}
	// Comparing hashes of equal length in constant time gives nothing away.
	got := sha256.Sum256([]byte(apiKey))
	valid := false
	for _, k := range keys {
		want := sha256.Sum256([]byte(k.APIKey))
		if k.APIKey != "" && subtle.ConstantTimeCompare(got[:], want[:]) == 1 {
			valid = true
		}
	}
	return valid, nil
}

func (s *Store) read() ([]Key, error) {
	data, err := os.ReadFile(s.path)
	if errors.Is(err, os.ErrNotExist) {
		return nil, nil
	}
	if err != nil {
		return nil, fmt.Errorf("read API keys: %w", err)
	}
	var keys []Key
	if err := json.Unmarshal(data, &keys); err != nil {
		return nil, fmt.Errorf("parse %s: %w", s.path, err)
	}
	return keys, nil
}

func (s *Store) write(keys []Key) error {
	if err := os.MkdirAll(filepath.Dir(s.path), 0o755); err != nil {
		return fmt.Errorf("create data dir: %w", err)
	}
	data, err := json.MarshalIndent(keys, "", "  ")
	if err != nil {
		return err
	}
	// Write to a temp file then rename, so a reader never sees a half-written
	// file. Only the owner may read it: it holds secrets.
	tmp := s.path + ".tmp"
	if err := os.WriteFile(tmp, data, 0o600); err != nil {
		return fmt.Errorf("write API keys: %w", err)
	}
	if err := os.Rename(tmp, s.path); err != nil {
		return fmt.Errorf("write API keys: %w", err)
	}
	return nil
}
