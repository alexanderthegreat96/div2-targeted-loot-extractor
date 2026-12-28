package main

import (
	"errors"
	"fmt"
	"io"
	"text/tabwriter"

	"div2-targeted-loot/internal/apikey"
)

const apiKeyUsage = `usage:
  apikey add <name>      create a key and print it
  apikey remove <name>   delete a key; it stops working at once
  apikey list            show every key`

// runAPIKey handles the "apikey" command.
func runAPIKey(args []string, store *apikey.Store, out io.Writer) error {
	switch {
	case len(args) == 2 && args[0] == "add":
		key, err := store.Add(args[1])
		if err != nil {
			return err
		}
		fmt.Fprintf(out, "Added %q to %s\n%s\n", key.Name, store.Path(), key.APIKey)
		return nil
	case len(args) == 2 && args[0] == "remove":
		if err := store.Remove(args[1]); err != nil {
			return err
		}
		fmt.Fprintf(out, "Removed %q from %s\n", args[1], store.Path())
		return nil
	case len(args) == 1 && args[0] == "list":
		keys, err := store.List()
		if err != nil {
			return err
		}
		if len(keys) == 0 {
			fmt.Fprintf(out, "No API keys in %s\n", store.Path())
			return nil
		}
		w := tabwriter.NewWriter(out, 0, 0, 2, ' ', 0)
		fmt.Fprintln(w, "NAME\tCREATED\tAPI KEY")
		for _, k := range keys {
			fmt.Fprintf(w, "%s\t%s\t%s\n", k.Name, k.CreatedAt.Format("2006-01-02"), k.APIKey)
		}
		return w.Flush()
	}
	return errors.New(apiKeyUsage)
}
